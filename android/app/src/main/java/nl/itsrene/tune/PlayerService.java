package nl.itsrene.tune;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.content.pm.PackageManager;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.IBinder;
import android.view.KeyEvent;
import android.os.PowerManager;
import android.os.SystemClock;
import android.util.Log;

import androidx.core.app.ServiceCompat;
import androidx.core.content.ContextCompat;

import java.io.File;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.ScheduledThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * The media notification: what is playing, with previous, play or pause and next, and a media session so the same
 * buttons work on the lock screen and with the screen off, and so the phone's volume keys move the speaker (remote
 * volume) while it plays. It is a foreground service of type mediaPlayback, so it keeps running when the window is
 * gone. Every call into Rust runs on one worker thread, one at a time, and the Rust side decides everything.
 *
 * <p>It asks the speaker now and then (see {@link PlayerRules}): live updates need the speaker to call the phone back,
 * which the emulator test cannot show, so this polls, gently and not at all often with the screen off. It goes away by
 * itself when the speaker has not played for a while, and with the Stop button.
 */
public class PlayerService extends Service {
    static final String EXTRA_ADDRESS = "address";
    /** The speaker's unit id, from the window: an address that now answers as another unit is refused. */
    static final String EXTRA_UNIT = "unit";
    /** The widget's buttons (#40): one command for the favourite room, in {@link #EXTRA_COMMAND}. */
    static final String ACTION_FAVOURITE = "nl.itsrene.tune.FAVOURITE";
    static final String EXTRA_COMMAND = "command";
    static final String ACTION_PAUSE = "nl.itsrene.tune.PAUSE";
    static final String ACTION_PLAY = "nl.itsrene.tune.PLAY";
    static final String ACTION_VOLUME = "nl.itsrene.tune.VOLUME";
    static final String ACTION_NEXT = "nl.itsrene.tune.NEXT";
    static final String ACTION_PREVIOUS = "nl.itsrene.tune.PREVIOUS";
    private static final String ACTION_STOP = "nl.itsrene.tune.STOP";
    private static final String CHANNEL = "player";
    private static final String TAG = "sonostune";
    private static final int NOTIFICATION = 1;
    /** Asking again soon after a button, because the speaker takes a moment to show the new track. */
    private static final long AFTER_BUTTON_MS = 2_000;

    private final ScheduledThreadPoolExecutor worker = new ScheduledThreadPoolExecutor(1);
    private NotificationManager notifications;
    private MediaSession session;
    private PowerManager power;
    private final PlayerRules rules = new PlayerRules();
    /** Guards `destroyed`, `current`, `next`, the session and the notification, so nothing is posted after the service is gone. */
    private final Object lock = new Object();
    private boolean destroyed;
    private NowStatus current = new NowStatus("", "sonostune", "Asking the speaker...", false, false);
    private ScheduledFuture<?> next;
    /** When the ask that is waiting runs (on {@link SystemClock#elapsedRealtime}), or -1 when none is waiting. */
    private long nextAt = -1;
    /** The player is being hidden: nothing is shown or asked any more, and the service ends when the worker is free. */
    private boolean stopping;
    /** The remote volume provider, and whether the session has it now (the phone's keys are the speaker's) or the phone's own. */
    private android.media.VolumeProvider volume;
    private volatile boolean remote;
    /** When the person last used a notification button or opened the app (elapsedRealtime), or -1. A Play key from elsewhere needs it to be recent. */
    private volatile long lastUse = -1;
    /** The speaker was given by the app or a notification button in this run (not only by a media key's intent): a Play may start it. */
    private volatile boolean speakerFromApp;
    /** Has the receiver been named while the session was playing? Android only remembers it from the session that is playing. */
    private boolean receiverAnnounced;
    /** Net presses of the volume keys not sent yet (up positive). The worker sends them as one change. */
    private final AtomicInteger presses = new AtomicInteger();
    /**
     * The speaker's address. It comes only from the start intent (the window passes it, and the notification's
     * buttons carry it back), and is kept here in memory only. This process never reads or writes the saved
     * address: the window's process is the only one that does, so the two never disagree.
     */
    private volatile String address = "";
    /** The unit id the window named for the address (kept by the window with the saved speaker, and handed over at every start). */
    private volatile String unit = "";
    /** The id of the latest start: Hide player ends the service with it, so a start that comes later keeps the service. */
    private volatile int lastStartId;
    /** When the phone last got an answer from the speaker (elapsedRealtime), or -1: a volume key checks again when it is old. */
    private volatile long lastRead = -1;
    private final BroadcastReceiver screenOn = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            // somebody looks at the phone: show what is playing now, not what it was a few minutes ago
            post(() -> run(null));
        }
    };

    @Override
    public void onCreate() {
        super.onCreate();
        notifications = getSystemService(NotificationManager.class);
        power = getSystemService(PowerManager.class);
        // delayed asks that are still waiting when the service ends must not run after it
        worker.setExecuteExistingDelayedTasksAfterShutdownPolicy(false);
        worker.setRemoveOnCancelPolicy(true);
        notifications.createNotificationChannel(new NotificationChannel(CHANNEL, getString(R.string.player_channel), NotificationManager.IMPORTANCE_LOW));
        session = new MediaSession(this, "sonostune");
        session.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                // The notification's and the lock screen's own Play always works. A Play from anywhere else (a headset, a car, a
                // Bluetooth connect that sends Play by itself) resumes the speaker only when the person used the app lately.
                // Only the system's own player counts as use: a car that sends Play at every connect must not renew its own leave.
                long now = SystemClock.elapsedRealtime();
                boolean ui = fromSystemUi();
                if (PlayerRules.playKeyAllowed(ui, speakerFromApp, lastUse, now)) {
                    if (ui) {
                        lastUse = now;
                    }
                    request(ACTION_PLAY);
                } else {
                    Log.i(TAG, "a play key from outside was ignored: nothing was used in the last few minutes");
                }
            }

            @Override
            public void onPause() {
                if (!PlayerRules.mayAct(speakerFromApp)) {
                    Log.i(TAG, "a media key from outside was ignored: the app has not named the speaker yet");
                    return;
                }
                touchFromSystemUi();
                request(ACTION_PAUSE);
            }

            @Override
            public void onSkipToNext() {
                if (!PlayerRules.mayAct(speakerFromApp)) {
                    Log.i(TAG, "a media key from outside was ignored: the app has not named the speaker yet");
                    return;
                }
                touchFromSystemUi();
                request(ACTION_NEXT);
            }

            @Override
            public void onSkipToPrevious() {
                if (!PlayerRules.mayAct(speakerFromApp)) {
                    Log.i(TAG, "a media key from outside was ignored: the app has not named the speaker yet");
                    return;
                }
                touchFromSystemUi();
                request(ACTION_PREVIOUS);
            }

            @Override
            public void onStop() {
                stop();
            }

            @Override
            public void onCustomAction(String action, android.os.Bundle extras) {
                if (ACTION_STOP.equals(action)) {
                    stop();
                }
            }
        });
        // The phone's volume keys move the speaker while it plays, with the screen off and outside the app: relative
        // steps, so the system never needs to know how loud the speaker is. The Rust side holds a burst to a few steps and to the limit.
        volume = new android.media.VolumeProvider(android.media.VolumeProvider.VOLUME_CONTROL_RELATIVE, 100, 50) {
            @Override
            public void onAdjustVolume(int direction) {
                keyPressed(MediaMap.direction(direction));
            }
        };
        // the session takes the keys only while the speaker plays (see show): until the first answer they are the phone's own
        // Android sends a media key (the play key, the headset button) to the session it takes for the media button
        // session, and with none set it goes nowhere: so name this service as the receiver (the same as androidx's
        // MediaButtonReceiver). The flags are deprecated and ignored on new systems, and cost nothing on old ones.
        session.setFlags(MediaSession.FLAG_HANDLES_MEDIA_BUTTONS | MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS);
        // mutable: the system fills the key into the intent when it sends it
        session.setMediaButtonReceiver(mediaButtonIntent());
        // not active until the app names a speaker and the first answer comes (see show): a start for a widget tap alone has none
        session.setActive(false);
        ContextCompat.registerReceiver(this, screenOn, new IntentFilter(Intent.ACTION_SCREEN_ON), ContextCompat.RECEIVER_NOT_EXPORTED);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        if (ACTION_FAVOURITE.equals(action)) {
            // a start like any other: a Hide player waiting to end the service must not end it under this tap, and a tap after
            // Hide player (the service is still ending) is only for the tap, so it ends itself and leaves no notification behind
            lastStartId = startId;
            return favourite(intent.getStringExtra(EXTRA_COMMAND), startId);
        }
        String given = intent == null ? null : intent.getStringExtra(EXTRA_ADDRESS);
        // only an address on the home network is used
        String valid = LocalAddress.clean(given);
        String unit = intent == null ? null : intent.getStringExtra(EXTRA_UNIT);
        // A media key's intent carries the speaker it was made for, which can be an old one (the person picked another since,
        // and the receiver was not rebuilt yet): it is believed only when the service has no speaker at all, and then only to read.
        boolean mediaKey = Intent.ACTION_MEDIA_BUTTON.equals(action);
        if (PlayerRules.takesSpeakerFromIntent(mediaKey, !address.isEmpty())) {
            boolean changed = false;
            if (valid != null && !valid.equals(address)) {
                address = valid;
                changed = true;
            }
            // the window names the unit for the address: a speaker that answers there as another unit later is refused (Rust)
            if (unit != null && !unit.trim().isEmpty()) {
                if (valid != null) {
                    final String named = valid;
                    final String unitId = unit.trim();
                    post(() -> Bridge.expect(named, unitId));
                }
                if (!unit.trim().equals(this.unit)) {
                    this.unit = unit.trim();
                    changed = true;
                }
            }
            if (valid != null && !mediaKey) {
                speakerFromApp = true;
            }
            if (changed) {
                // the receiver the system keeps must name the speaker now chosen, not the one before
                synchronized (lock) {
                    session.setMediaButtonReceiver(mediaButtonIntent());
                    receiverAnnounced = false;
                }
            }
        }
        lastStartId = startId;
        // Hide player. The service is in the foreground already when its own button is pressed, so there is no
        // notification to promise first (a service that was started to go at once is not asked for one).
        if (ACTION_STOP.equals(action)) {
            stop();
            return START_NOT_STICKY;
        }
        // Anything else that starts the service while it is being hidden (the window opened again) cancels the hide:
        // stop() ends the service with the id of its last start, which a newer start makes void.
        synchronized (lock) {
            stopping = false;
        }
        // opening the app, or a button of the notification, is use: a Play key from outside is believed for a few minutes after it
        if (action == null || ACTION_PLAY.equals(action) || ACTION_PAUSE.equals(action) || ACTION_NEXT.equals(action) || ACTION_PREVIOUS.equals(action)) {
            lastUse = SystemClock.elapsedRealtime();
        }
        // Android wants the notification within seconds of the start, before any network call
        ServiceCompat.startForeground(this, NOTIFICATION, build(current), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        if (BuildConfig.DEBUG && ACTION_VOLUME.equals(action)) {
            // debug builds only, for the emulator test: the system's volume control on this session, as a key would do (adjust: 1 up, -1 down)
            session.getController().adjustVolume(intent.getIntExtra("adjust", 0), 0);
            return START_NOT_STICKY;
        }
        if (Intent.ACTION_MEDIA_BUTTON.equals(action)) {
            // a media key that came in as an intent: hand it to the session, which calls the callbacks above
            KeyEvent key = intent.getParcelableExtra(Intent.EXTRA_KEY_EVENT); // the typed form needs Android 13
            if (key == null && BuildConfig.DEBUG && intent.hasExtra("key_code")) {
                // debug builds only, for the emulator test: a media key given by its number, since adb cannot send an event
                int code = intent.getIntExtra("key_code", KeyEvent.KEYCODE_UNKNOWN);
                session.getController().dispatchMediaButtonEvent(new KeyEvent(KeyEvent.ACTION_DOWN, code));
                key = new KeyEvent(KeyEvent.ACTION_UP, code);
            }
            if (key != null) {
                session.getController().dispatchMediaButtonEvent(key);
            }
            // read the speaker, so the notification shows it (not "Asking the speaker..." for good) and the idle limit runs
            request(null);
            return START_NOT_STICKY;
        }
        request(action);
        // if the system ends the service, do not restart it blind: the person starts it again
        return START_NOT_STICKY;
    }

    /** Was this call made by the system's own player (the notification shade or the lock screen) and not by a headset or another app? */
    private boolean fromSystemUi() {
        // getCurrentControllerInfo needs Android 9 (API 28) and the app runs on Android 8 (26). Below 28 the lock screen's Play
        // cannot be told from a headset's, so it is held back like any outside Play unless the app or a notification button was
        // used in the last few minutes. The notification's own buttons are intents there and always work. The README says so.
        return Build.VERSION.SDK_INT >= 28 && "com.android.systemui".equals(session.getCurrentControllerInfo().getPackageName());
    }

    /** A button of the system's own player counts as use of the app, for the Play keys that come from elsewhere. */
    private void touchFromSystemUi() {
        if (fromSystemUi()) {
            lastUse = SystemClock.elapsedRealtime();
        }
    }

    /** Names this service as the media button receiver, with the speaker it is for (the system fills the key in). */
    private PendingIntent mediaButtonIntent() {
        Intent intent = new Intent(Intent.ACTION_MEDIA_BUTTON).setClass(this, PlayerService.class).putExtra(EXTRA_ADDRESS, address).putExtra(EXTRA_UNIT, unit);
        return PendingIntent.getForegroundService(this, 0, intent, PendingIntent.FLAG_MUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    /** May a notification be shown? Android 13 and newer ask for it. */
    private boolean mayNotify() {
        return Build.VERSION.SDK_INT < 33 || checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED;
    }

    /**
     * Hide the player. The notification goes at once. The service ends when the worker is free, so a call into the speaker
     * that is half done (a Pause, a volume step) finishes first and is not cut off by the end of the service.
     */
    private void stop() {
        synchronized (lock) {
            stopping = true;
            if (next != null) {
                next.cancel(false);
                next = null;
                nextAt = -1;
            }
            stopForeground(STOP_FOREGROUND_REMOVE);
            notifications.cancel(NOTIFICATION);
        }
        // with the id of the latest start: a start that comes while this waits for the worker keeps the service
        final int id = lastStartId;
        post(() -> stopSelf(id));
    }

    /** A button, or the start: do it on the worker, then show what the speaker says. */
    private void request(String action) {
        post(() -> run(action));
    }

    /** Hand work to the worker; once the service is gone there is no worker, and a late button press is dropped. */
    private void post(Runnable work) {
        try {
            worker.execute(work);
        } catch (java.util.concurrent.RejectedExecutionException gone) {
            Log.i(TAG, "the service is gone, dropped a late request");
            if (stopping) {
                stopSelf(lastStartId);
            }
        }
    }

    /** The phone's volume key: only counted here (this runs on the main thread), the worker sends it. */
    private void keyPressed(int direction) {
        // only while the session has the keys (the speaker plays); a press that was already on its way when that ended is dropped
        if (direction == 0 || !remote) {
            return;
        }
        if (!PlayerRules.mayAct(speakerFromApp)) {
            Log.i(TAG, "a volume key was ignored: the app has not named the speaker yet");
            return;
        }
        presses.addAndGet(direction);
        post(this::sendPresses);
    }

    private void sendPresses() {
        int net = presses.getAndSet(0);
        synchronized (lock) {
            // after Hide player (or the end of the service) no key moves the speaker
            if (stopping || destroyed) {
                return;
            }
        }
        if (net == 0 || address.isEmpty()) {
            return;
        }
        if (!Finder.localNetworkAllowed(this)) {
            // Android 17 keeps the app off the home network until the person allows it: the key sends nothing, and the notification says why
            Log.i(TAG, "volume keys: the home network is not allowed");
            show(NowStatus.noLocalNetwork());
            return;
        }
        try {
            // the settings folder is the one the window's process uses (the files folder); the key limit is read from it
            // The first key of a burst checks the speaker again when the last read is old (the screen off reads rarely, and
            // someone may have paused it from another app): a speaker that does not play refuses the keys.
            boolean recheck = PlayerRules.needsFreshRead(lastRead, SystemClock.elapsedRealtime());
            String line = Bridge.volumeKeys(address, net, new File(getFilesDir(), "sonostune").getPath(), recheck ? 1 : 0);
            Log.i(TAG, "volume keys " + net + ": " + line);
            if (NowStatus.fromJson(line).failed) {
                // refused (not playing, the limit, another speaker): read the speaker, so the session lets go of the keys if it must
                run(null);
            } else if (recheck) {
                lastRead = SystemClock.elapsedRealtime();
            }
        } catch (Throwable t) {
            Log.w(TAG, "volume keys failed", t);
        }
    }

    private void run(String action) {
        synchronized (lock) {
            // this is the ask that was waiting, now running: it is not waiting any more
            if (nextAt >= 0 && nextAt <= SystemClock.elapsedRealtime()) {
                nextAt = -1;
            }
            if (stopping || destroyed) {
                return;
            }
        }
        try {
            work(address, action);
        } catch (Throwable t) {
            // a panic in the Rust library arrives here as an exception: say so, and keep the app alive
            show(NowStatus.unreadable());
        }
        afterAnswer();
    }

    /**
     * A tap on the widget: press one button for the favourite room and draw the widget again. Android wants the notification
     * within seconds of the start, so it is posted first. When the notification was not already running (the window did not start
     * this service), the service ends when the tap is done.
     */
    private int favourite(String command, int startId) {
        final boolean onlyForTheTap;
        synchronized (lock) {
            onlyForTheTap = address.isEmpty() || stopping;
        }
        ServiceCompat.startForeground(this, NOTIFICATION, build(current), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        final Context app = getApplicationContext();
        final String word = command == null ? "now" : command;
        worker.execute(() -> {
            try {
                FavouriteWidget.show(app, Favourite.act(app, word));
            } catch (Throwable t) {
                // a panic in the Rust library arrives here as an exception: say so, and keep the app alive
                FavouriteWidget.show(app, FavouriteStatus.unreadable());
            } finally {
                if (onlyForTheTap) {
                    stopSelf(startId);
                }
            }
        });
        return START_NOT_STICKY;
    }

    private void work(String address, String action) {
        if (!Finder.localNetworkAllowed(this)) {
            // Android 17 keeps the app off the home network until the person allows it: say so, and send nothing
            show(NowStatus.noLocalNetwork());
            return;
        }
        if (address.isEmpty()) {
            show(NowStatus.noAddress());
            return;
        }
        String said = null;
        if (ACTION_PAUSE.equals(action)) {
            said = Bridge.pause(address);
        } else if (ACTION_PLAY.equals(action)) {
            said = Bridge.resume(address);
        } else if (ACTION_NEXT.equals(action)) {
            said = Bridge.next(address);
        } else if (ACTION_PREVIOUS.equals(action)) {
            said = Bridge.previous(address);
        }
        if (said != null) {
            // the person pressed a button: that is the one change this makes to a speaker
            NowStatus result = NowStatus.fromJson(said);
            if (result.failed) {
                show(result);
                return;
            }
        }
        NowStatus answer = NowStatus.fromJson(Bridge.now(address));
        if (!answer.failed) {
            lastRead = SystemClock.elapsedRealtime();
        }
        show(answer);
        if (said != null) {
            schedule(AFTER_BUTTON_MS);
        }
    }

    /** The speaker answered (or not): go away if it has been quiet too long, else ask again after a while. */
    private void afterAnswer() {
        // Without the notification permission nothing is shown and the session takes no keys, so there is nothing to keep up to date.
        // Android would let a foreground service run with its notification hidden, but that is a speaker asked every few seconds for
        // nobody. The service ends; the app starts it again when it is opened, or when the permission is given.
        if (!mayNotify()) {
            Log.i(TAG, "no permission to show the notification, so the player ends");
            stopSelf();
            return;
        }
        boolean idle;
        long delay;
        synchronized (lock) {
            idle = rules.idleTooLong(current.playing(), SystemClock.elapsedRealtime());
            delay = PlayerRules.delayMs(power.isInteractive(), current.playing());
        }
        if (idle) {
            Log.i(TAG, "nothing has played for a while, the notification goes");
            stopSelf();
        } else {
            schedule(delay);
        }
    }

    /** Ask the speaker again after `ms`, unless an ask that comes sooner is already waiting (that one is not pushed away). */
    private void schedule(long ms) {
        synchronized (lock) {
            if (destroyed || stopping) {
                return;
            }
            long at = SystemClock.elapsedRealtime() + ms;
            if (next != null && nextAt > SystemClock.elapsedRealtime() && !PlayerRules.replacesPending(nextAt, at)) {
                return;
            }
            if (next != null) {
                next.cancel(false);
            }
            nextAt = at;
            next = worker.schedule(() -> run(null), ms, TimeUnit.MILLISECONDS);
        }
    }

    private void show(NowStatus status) {
        synchronized (lock) {
            if (destroyed || stopping) {
                return;
            }
            current = status;
            boolean may = mayNotify();
            // Without the notification permission nobody sees that the session exists, so it takes no keys and is not active.
            session.setActive(MediaMap.sessionActive(may));
            // The phone's volume keys are the speaker's only while it plays; paused or idle they are the phone's own.
            boolean wantRemote = MediaMap.remoteVolume(status, may);
            if (wantRemote != remote) {
                if (wantRemote) {
                    session.setPlaybackToRemote(volume);
                } else {
                    session.setPlaybackToLocal(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build());
                }
                remote = wantRemote;
            }
            session.setMetadata(new MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, status.track.isEmpty() ? status.title : status.track)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, status.artist)
                    .putString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE, status.room)
                    .build());
            PlaybackState.Builder state = new PlaybackState.Builder()
                    .setActions(MediaMap.actions(status))
                    .setState(MediaMap.playbackState(status), PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1.0f)
                    .addCustomAction(ACTION_STOP, getString(R.string.player_stop), android.R.drawable.ic_menu_close_clear_cancel);
            if (status.failed) {
                state.setErrorMessage(status.title);
            }
            session.setPlaybackState(state.build());
            // While paused, Android sends a play key to the receiver it remembered from the last time the session played.
            // It only remembers one named while the session is the one playing, so name it again then, once per play.
            if (status.playing()) {
                if (!receiverAnnounced) {
                    session.setMediaButtonReceiver(mediaButtonIntent());
                    receiverAnnounced = true;
                }
            } else {
                receiverAnnounced = false;
            }
            notifications.notify(NOTIFICATION, build(status));
        }
    }

    private Notification build(NowStatus status) {
        Notification.Builder b = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setContentTitle(status.title)
                .setContentText(status.text)
                .setSubText(status.room.isEmpty() ? null : status.room)
                .setOnlyAlertOnce(true)
                .setOngoing(true)
                // what is playing shows on the lock screen too, which is the point of a media notification
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setCategory(Notification.CATEGORY_TRANSPORT)
                .setContentIntent(PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT));
        // from Android 13 the buttons come from the session's state, and these are the ones older phones show
        if (!status.failed && status.canPrevious) {
            b.addAction(button(android.R.drawable.ic_media_previous, R.string.player_previous, ACTION_PREVIOUS));
        }
        if (!status.failed && status.canPause) {
            if ("playing".equals(status.state)) {
                b.addAction(button(android.R.drawable.ic_media_pause, R.string.player_pause, ACTION_PAUSE));
            } else {
                b.addAction(button(android.R.drawable.ic_media_play, R.string.player_play, ACTION_PLAY));
            }
        }
        if (!status.failed && status.canNext) {
            b.addAction(button(android.R.drawable.ic_media_next, R.string.player_next, ACTION_NEXT));
        }
        b.addAction(button(android.R.drawable.ic_menu_close_clear_cancel, R.string.player_stop, ACTION_STOP));
        int transport = MediaMap.transportButtons(status);
        int[] compact = new int[transport];
        for (int i = 0; i < transport; i++) {
            compact[i] = i;
        }
        b.setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(compact));
        return b.build();
    }

    private Notification.Action button(int icon, int label, String name) {
        return new Notification.Action.Builder(Icon.createWithResource(this, icon), getString(label), action(name)).build();
    }

    private PendingIntent action(String name) {
        Intent intent = new Intent(this, PlayerService.class).setAction(name).putExtra(EXTRA_ADDRESS, address).putExtra(EXTRA_UNIT, unit);
        return PendingIntent.getService(this, name.hashCode(), intent, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    @Override
    public void onDestroy() {
        synchronized (lock) {
            destroyed = true;
            if (next != null) {
                next.cancel(false);
            }
            // no notification is left behind without a service, and no session without a notification
            stopForeground(STOP_FOREGROUND_REMOVE);
            notifications.cancel(NOTIFICATION);
            session.setActive(false);
            session.release();
        }
        unregisterReceiver(screenOn);
        // let a call that is under way finish (it is in the speaker's hands by now); nothing new starts
        worker.shutdown();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
