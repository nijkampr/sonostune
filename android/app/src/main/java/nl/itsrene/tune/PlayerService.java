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
import android.graphics.drawable.Icon;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.IBinder;
import android.view.KeyEvent;
import android.os.PowerManager;
import android.os.SystemClock;
import android.util.Log;

import androidx.core.app.ServiceCompat;
import androidx.core.content.ContextCompat;

import java.io.File;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.Executors;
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

    private final ScheduledExecutorService worker = Executors.newSingleThreadScheduledExecutor();
    private NotificationManager notifications;
    private MediaSession session;
    private PowerManager power;
    private final PlayerRules rules = new PlayerRules();
    /** Guards `destroyed`, `current`, `next`, the session and the notification, so nothing is posted after the service is gone. */
    private final Object lock = new Object();
    private boolean destroyed;
    private NowStatus current = new NowStatus("", "sonostune", "Asking the speaker...", false, false);
    private ScheduledFuture<?> next;
    /** Names this service as the media button receiver. */
    private PendingIntent mediaButton;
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
        notifications.createNotificationChannel(new NotificationChannel(CHANNEL, getString(R.string.player_channel), NotificationManager.IMPORTANCE_LOW));
        session = new MediaSession(this, "sonostune");
        session.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                request(ACTION_PLAY);
            }

            @Override
            public void onPause() {
                request(ACTION_PAUSE);
            }

            @Override
            public void onSkipToNext() {
                request(ACTION_NEXT);
            }

            @Override
            public void onSkipToPrevious() {
                request(ACTION_PREVIOUS);
            }

            @Override
            public void onStop() {
                stopSelf();
            }

            @Override
            public void onCustomAction(String action, android.os.Bundle extras) {
                if (ACTION_STOP.equals(action)) {
                    stopSelf();
                }
            }
        });
        // The phone's volume keys move the speaker while it plays, with the screen off and outside the app: relative
        // steps, so the system never needs to know how loud the speaker is. The Rust side holds a burst to a few steps and to the limit.
        session.setPlaybackToRemote(new android.media.VolumeProvider(android.media.VolumeProvider.VOLUME_CONTROL_RELATIVE, 100, 50) {
            @Override
            public void onAdjustVolume(int direction) {
                keyPressed(MediaMap.direction(direction));
            }
        });
        // Android sends a media key (the play key, the headset button) to the session it takes for the media button
        // session, and with none set it goes nowhere: so name this service as the receiver (the same as androidx's
        // MediaButtonReceiver). The flags are deprecated and ignored on new systems, and cost nothing on old ones.
        session.setFlags(MediaSession.FLAG_HANDLES_MEDIA_BUTTONS | MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS);
        // mutable: the system fills the key into the intent when it sends it
        mediaButton = PendingIntent.getForegroundService(this, 0, new Intent(Intent.ACTION_MEDIA_BUTTON).setClass(this, PlayerService.class), PendingIntent.FLAG_MUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        session.setMediaButtonReceiver(mediaButton);
        session.setActive(true);
        ContextCompat.registerReceiver(this, screenOn, new IntentFilter(Intent.ACTION_SCREEN_ON), ContextCompat.RECEIVER_NOT_EXPORTED);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        String given = intent == null ? null : intent.getStringExtra(EXTRA_ADDRESS);
        // only an address on the home network is used
        String valid = LocalAddress.clean(given);
        if (valid != null) {
            address = valid;
        }
        // Android wants the notification within seconds of the start, before any network call
        ServiceCompat.startForeground(this, NOTIFICATION, build(current), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        if (ACTION_STOP.equals(action)) {
            stopSelf();
            return START_NOT_STICKY;
        }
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
            return START_NOT_STICKY;
        }
        request(action);
        // if the system ends the service, do not restart it blind: the person starts it again
        return START_NOT_STICKY;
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
        }
    }

    /** The phone's volume key: only counted here (this runs on the main thread), the worker sends it. */
    private void keyPressed(int direction) {
        if (direction == 0) {
            return;
        }
        presses.addAndGet(direction);
        post(this::sendPresses);
    }

    private void sendPresses() {
        int net = presses.getAndSet(0);
        if (net == 0 || address.isEmpty()) {
            return;
        }
        try {
            // the settings folder is the one the window's process uses (the files folder); the key limit is read from it
            String line = Bridge.volumeKeys(address, net, new File(getFilesDir(), "sonostune").getPath());
            Log.i(TAG, "volume keys " + net + ": " + line);
        } catch (Throwable t) {
            Log.w(TAG, "volume keys failed", t);
        }
    }

    private void run(String action) {
        try {
            work(address, action);
        } catch (Throwable t) {
            // a panic in the Rust library arrives here as an exception: say so, and keep the app alive
            show(NowStatus.unreadable());
        }
        afterAnswer();
    }

    private void work(String address, String action) {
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
        show(NowStatus.fromJson(Bridge.now(address)));
        if (said != null) {
            schedule(AFTER_BUTTON_MS);
        }
    }

    /** The speaker answered (or not): go away if it has been quiet too long, else ask again after a while. */
    private void afterAnswer() {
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

    /** Ask the speaker again after `ms`, in place of an ask that was already waiting. */
    private void schedule(long ms) {
        synchronized (lock) {
            if (destroyed) {
                return;
            }
            if (next != null) {
                next.cancel(false);
            }
            next = worker.schedule(() -> run(null), ms, TimeUnit.MILLISECONDS);
        }
    }

    private void show(NowStatus status) {
        synchronized (lock) {
            if (destroyed) {
                return;
            }
            current = status;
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
                    session.setMediaButtonReceiver(mediaButton);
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
        Intent intent = new Intent(this, PlayerService.class).setAction(name).putExtra(EXTRA_ADDRESS, address);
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
        worker.shutdownNow();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
