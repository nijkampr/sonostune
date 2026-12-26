package nl.itsrene.tune;

import android.Manifest;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.content.ClipData;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.os.Build;
import android.os.Bundle;
import android.os.SystemClock;
import android.provider.Settings;
import android.util.Log;
import android.view.HapticFeedbackConstants;
import android.view.KeyEvent;
import android.view.View;
import android.window.OnBackInvokedDispatcher;
import android.widget.Toast;

import androidx.core.content.ContextCompat;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowInsetsCompat;

import com.google.androidgamesdk.GameActivity;

/** The window. All the work happens in the Rust library named in the manifest. */
public class MainActivity extends GameActivity {
    private static final String PREFS = "player";
    /** Kept once the person has been asked about notifications, so the question is not asked at every start. */
    private static final String ASKED_NOTIFICATIONS = "notification_asks";
    private static final String UNIT = "unit";
    /** The open window, for the Rust side to reach (it calls from its own thread). */
    private static volatile MainActivity current;
    /** The question about notifications was asked in this run of the app: not twice. */
    private static boolean askedThisRun;
    /** Android 17: the person allows this app to reach devices on the home network (speakers). A runtime permission, in the Nearby devices group. */
    static final String LOCAL_NETWORK = "android.permission.ACCESS_LOCAL_NETWORK";
    // not 1 (notifications) and not MicAccess.REQUEST (2)
    private static final int ASK_LOCAL_NETWORK = 3;
    /** The question about the home network was asked in this run of the app: not twice. */
    private static boolean askedLocalNetworkThisRun;
    /** The number of this window's question in {@link LocalNetworkGate}: an answer that comes late for an older window releases nothing here. */
    private long localNetworkQuestion;
    /** Android cancelled its box without an answer: the question is shown again when the window is back in front. */
    private boolean askLocalNetworkAgain;
    /** The home network was allowed when the window last looked: a change to allowed means the person came back from the settings. */
    private boolean localNetworkWasAllowed;
    /** Debug builds only: {@code --ez no_multicast_lock true} searches without the multicast lock, to see what it changes. */
    private static final String EXTRA_NO_LOCK = "no_multicast_lock";
    /** Debug builds only: ask for the microphone at launch (see {@link #askMicWhenToldTo}). */
    private static final String EXTRA_ASK_MIC = "ask_mic";

    static {
        System.loadLibrary("sonostune_android");
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        // An older window of this process that is not destroyed yet. GameActivity keeps one native window per process: super.onCreate below ends the
        // older one and waits for its Rust loop, and that loop only stops when it is told its window is gone, which its onDestroy does too late.
        // Without this the app hangs. The process ends after the put-back, as it does for any window that is gone.
        if (current != null) {
            Log.w("sonostune", "a window was opened before the last one was gone, ending the old one");
            Bridge.windowGone();
        }
        // before the Rust side starts: a search that starts while the question about the home network is on screen waits for its answer
        if (PlayerRules.askForLocalNetwork(Build.VERSION.SDK_INT, Finder.localNetworkAllowed(this), askedLocalNetworkThisRun)) {
            localNetworkQuestion = LocalNetworkGate.expect();
        }
        localNetworkWasAllowed = Finder.localNetworkAllowed(this);
        // before the Rust side starts: its search asks for the lock, the announcements and the network state
        Finder.start(this, BuildConfig.DEBUG && getIntent() != null && getIntent().getBooleanExtra(EXTRA_NO_LOCK, false));
        // saying something with the phone's own voice (#307)
        Speech.start(this);
        // the clock rules' alarm (#88): the window can set it, and the question for the exact-alarm access is shown here
        ClockAlarm.attach(this);
        // the microphone's question and settings page (#38)
        MicAccess.attach(this);
        // before the Rust side starts, so its first frame is drawn at the phone's text size
        Bridge.textScale(getResources().getConfiguration().fontScale);
        Bridge.animations(animationsAllowed());
        // before the Rust side starts: a destroy that comes early is then still counted as this window's (#102)
        Bridge.windowCreated();
        // before super.onCreate: the Rust window starts in there and can say it has a speaker at once
        current = this;
        super.onCreate(savedInstanceState);
        keepClearOfTheBars();
        // Android 16 and newer ignore the opt-out in the manifest for an app built for them and send Back here instead of to onBackPressed
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::onBackPressed);
        }
        askForLocalNetwork();
        askMicWhenToldTo(getIntent());
        Shortcuts.publishAsync(this);
        // not when the system makes the window again after it was closed: the share it came with was answered or dropped long ago
        if (savedInstanceState == null) {
            shareArrived(getIntent());
        }
    }

    /**
     * Every time the window comes to the front: the media notification starts if it is not there, so a player that was hidden
     * ("Hide player" lasts until the app is opened again) comes back. A window that stays open keeps it hidden.
     */
    @Override
    protected void onStart() {
        super.onStart();
        Bridge.windowShown();
        startPlayer();
    }

    /** Debug builds only: {@code --ez ask_mic true} shows the microphone question as tapping measure does, so the emulator test can answer it. */
    private void askMicWhenToldTo(Intent intent) {
        if (BuildConfig.DEBUG && intent != null && intent.getBooleanExtra(EXTRA_ASK_MIC, false)) {
            MicAccess.ask();
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        askMicWhenToldTo(intent);
        shareArrived(intent);
    }

    /**
     * Another app shared something (#41), passed on by {@link ShareActivity}. It goes to the Rust side, which keeps it until a room is
     * picked and the person says yes: nothing plays from here. Intents the system brings back from the recent apps are not new shares.
     * Anything can be sent to this activity, so a share that can't be read is dropped, and the address is never logged.
     */
    private void shareArrived(Intent intent) {
        if (intent == null || !Intent.ACTION_SEND.equals(intent.getAction()) || (intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) {
            return;
        }
        // only what came through ShareActivity: any app can start this activity with a send intent of its own
        if (!ShareIntent.trusted(intent.getStringExtra(ShareActivity.EXTRA_VIA), ShareActivity.VIA)) {
            Log.w("sonostune", "a send that did not come through the share entry was ignored");
            setIntent(new Intent(this, MainActivity.class));
            return;
        }
        try {
            String stream = null;
            ClipData clip = intent.getClipData();
            if (clip != null && clip.getItemCount() > 0 && clip.getItemAt(0).getUri() != null) {
                stream = clip.getItemAt(0).getUri().toString();
            }
            CharSequence text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT);
            ShareIntent share = ShareIntent.of(intent.getAction(), intent.getType(), text == null ? null : text.toString(), stream);
            Log.i("sonostune", "something was shared: " + (share.usable() ? share.kind : "nothing usable"));
            String mime = intent.getType() == null ? "" : intent.getType();
            // the name is asked of the other app's provider, which can be slow: not on the main thread. One thread, so shares keep their order.
            SHARES.execute(() -> {
                try {
                    String name = share.kind.equals(ShareIntent.FILE) ? displayName(Uri.parse(share.value)) : "";
                    Bridge.shared(share.kind, share.value, name, mime);
                } catch (RuntimeException e) {
                    Log.w("sonostune", "a share could not be read: " + e.getClass().getSimpleName());
                }
            });
        } catch (RuntimeException e) {
            Log.w("sonostune", "a share could not be read: " + e.getClass().getSimpleName());
        } finally {
            // handled: a later start of this activity must not look at it again
            setIntent(new Intent(this, MainActivity.class));
        }
    }

    /** Passes shares to the Rust side one after the other, off the main thread. */
    private static final java.util.concurrent.ExecutorService SHARES = java.util.concurrent.Executors.newSingleThreadExecutor();

    /** The name the other app gave the file, or empty. The other app decides it: the Rust side cleans it. */
    private String displayName(Uri uri) {
        try (Cursor c = getContentResolver().query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                String name = c.getString(0);
                return name == null ? "" : name;
            }
        } catch (RuntimeException e) {
            // no name is fine: the file is played under a plain one
        }
        return "";
    }

    /**
     * The Rust side asks for the bytes of a shared file after the person said yes (it calls from its own thread). A file descriptor to read
     * from, which the Rust side closes, or -1 when the file is no longer there or the permission to read it is gone. Only content addresses.
     */
    static int openShared(String uri) {
        MainActivity window = current;
        if (window == null || uri == null) {
            return -1;
        }
        try {
            Uri parsed = Uri.parse(uri);
            if (!"content".equals(parsed.getScheme()) || ShareIntent.isOwn(uri, ShareIntent.OWN_PACKAGE) || ShareIntent.isOwn(uri, window.getPackageName())) {
                return -1;
            }
            try (ParcelFileDescriptor file = window.getContentResolver().openFileDescriptor(parsed, "r")) {
                return file == null ? -1 : file.detachFd();
            }
        } catch (Exception e) {
            return -1;
        }
    }

    private final EditorActions editorActions = new EditorActions();

    /**
     * The keyboard reads the box that has the focus again (#311). A box asks for its own kind of keyboard (see {@code ime.rs}), and the
     * keyboard only looks at that when its input restarts. Called from the window's thread, so the restart is made on the main one.
     */
    static void restartKeyboard() {
        MainActivity window = current;
        if (window == null) {
            return;
        }
        window.runOnUiThread(() -> {
            android.view.View focused = window.getCurrentFocus();
            android.view.inputmethod.InputMethodManager imm = window.getSystemService(android.view.inputmethod.InputMethodManager.class);
            if (focused != null && imm != null) {
                imm.restartInput(focused);
            }
        });
    }

    /**
     * The keyboard's Enter and Done keys (#298). The window's text input does not send them on as keys but as an "editor action",
     * which the window library drops, so no box ever saw Enter on a phone. Here the action becomes the Enter key again, sent the
     * way a key from a computer's keyboard arrives, and the library's own copy of the action is not passed on.
     */
    @Override
    public void onEditorAction(int action) {
        long now = SystemClock.uptimeMillis();
        if (!editorActions.takes(now)) {
            return;
        }
        Log.i("sonostune", "the keyboard's Enter or Done key: sent to the window as Enter");
        onKeyDown(KeyEvent.KEYCODE_ENTER, new KeyEvent(now, now, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ENTER, 0));
        onKeyUp(KeyEvent.KEYCODE_ENTER, new KeyEvent(now, now, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ENTER, 0));
    }

    /** The press of a volume key that the window took, until its key comes up: that key up is ours too. */
    private boolean tookVolumeKey;

    /**
     * While the window is open the phone's volume keys move the speaker, not the phone. Asked first, before the
     * window or the system see the key: a key the window takes is not passed on, so the phone's own volume stays.
     * A key the window does not take (no speaker yet, a measurement running) is left to the phone as always.
     */
    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        // Back as a key, when the manifest's opt-out is honoured. The window's text input takes it before the activity's onBackPressed
        // would (the emulator test saw Back vanish on Android 16, #205), so it is answered here, on key up as the system does.
        if (event.getKeyCode() == KeyEvent.KEYCODE_BACK) {
            if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) {
                onBackPressed();
            }
            return true;
        }
        int direction = VolumeKeys.direction(event.getKeyCode());
        if (direction != 0) {
            if (event.getAction() == KeyEvent.ACTION_DOWN) {
                // a key held down repeats: every repeat is a press, and the Rust side folds them into one change
                try {
                    tookVolumeKey = Bridge.volumeKey(direction);
                } catch (RuntimeException e) {
                    // a panic in the Rust side arrives as an exception: the key stays the phone's own
                    Log.w("sonostune", "the volume key failed", e);
                    tookVolumeKey = false;
                }
                if (tookVolumeKey) {
                    return true;
                }
            } else if (event.getAction() == KeyEvent.ACTION_UP && tookVolumeKey) {
                tookVolumeKey = false;
                return true;
            }
        }
        return super.dispatchKeyEvent(event);
    }

    /**
     * Android 15 and newer draw every app edge to edge: under the status bar, the gesture bar and the camera hole, and under the keyboard
     * (the manifest's resize is gone). The window library draws where it is given and knows nothing of those, so its title and buttons
     * landed under the clock (found by the emulator test on Android 16, #205). The window now gets the spaces as numbers (dp, {@link Bridge#insets})
     * and keeps clear of them itself: its bar at the bottom reaches the edge of the screen with its words above the gesture bar, and the bar steps
     * aside for the keyboard. Nothing pads the view. Older Androids already keep the window clear of the bars: the numbers are then zero.
     */
    private void keepClearOfTheBars() {
        // the strips the window does not draw on show the window's own colour, the app's dark one
        // The window is always dark, whatever the phone's theme is (see ui/gui/theme.rs), so the strips stay dark too and the clock and
        // the battery are drawn in light icons: on a phone in the light theme the system would draw dark ones, which vanish on this colour.
        getWindow().getDecorView().setBackgroundColor(0xFF0A0B0D);
        androidx.core.view.WindowInsetsControllerCompat appearance = androidx.core.view.WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView());
        appearance.setAppearanceLightStatusBars(false);
        appearance.setAppearanceLightNavigationBars(false);
        View content = findViewById(android.R.id.content);
        ViewCompat.setOnApplyWindowInsetsListener(content, (view, insets) -> {
            Insets bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() | WindowInsetsCompat.Type.displayCutout());
            // the keyboard's inset holds the gesture bar under it: the whole space the keyboard takes from the bottom, and 0 while it is hidden
            int keyboard = insets.isVisible(WindowInsetsCompat.Type.ime()) ? insets.getInsets(WindowInsetsCompat.Type.ime()).bottom : 0;
            float density = getResources().getDisplayMetrics().density;
            Bridge.insets(bars.left / density, bars.top / density, bars.right / density, bars.bottom / density, keyboard / density);
            view.setPadding(0, 0, 0, 0);
            return WindowInsetsCompat.CONSUMED;
        });
    }

    /**
     * Back (#205). When the window has a page to go back to (any page but Playing) it goes one page back, and an open question or menu is closed first; on Playing the app leaves the screen. Both
     * ways in end here: the system's Back callback (Android 13 and newer, when it is on) and onBackPressed (when the manifest turns it off).
     *
     * Leaving moves the app to the back and keeps the window, as Home does and as Android 12 and newer do by themselves for an app opened from
     * its icon. It must not finish the window: opened again before the system has destroyed the old one, the new window would share its process
     * with the old one, and that hangs (see onCreate).
     */
    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        boolean took;
        try {
            took = Bridge.backPressed();
        } catch (RuntimeException e) {
            // a panic in the Rust side arrives as an exception: Back leaves, as it would without it
            Log.w("sonostune", "back failed", e);
            took = false;
        }
        Log.i("sonostune", took ? "back: one screen back" : "back: nothing to go back to, leaving");
        if (!took && !moveTaskToBack(true)) {
            super.onBackPressed();
        }
    }

    /** The phone's own switch for animations: the animator duration scale is 0 when they are off. */
    private boolean animationsAllowed() {
        return MotionRules.animationsAllowed(Settings.Global.getFloat(getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1f));
    }

    private static long lastTickMs = -1;

    /**
     * A short tick from the phone's own touch feedback, for the window's controls (#312). It goes through the view, so the phone's setting for touch
     * feedback decides and the app needs no VIBRATE permission. Called from the window's thread; the tick is given on the main thread.
     */
    static void tick() {
        MainActivity window = current;
        long now = SystemClock.elapsedRealtime();
        synchronized (MainActivity.class) {
            if (window == null || !MotionRules.tickDue(lastTickMs, now)) {
                return;
            }
            lastTickMs = now;
        }
        window.runOnUiThread(() -> window.getWindow().getDecorView().performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK));
    }

    /** The text size was changed in the phone's settings. The activity is kept (the manifest lists fontScale), so the window follows it from here. */
    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        Bridge.textScale(newConfig.fontScale);
    }

    /**
     * The window is off the screen (Home, another app, the screen off): a measurement stops and the speaker is put back (#38).
     * A person who leaves cannot hear or stop the noise, so it must not go on. The permission question does not take the
     * window off the screen for good: its answer still comes back to {@link #onRequestPermissionsResult}.
     */
    @Override
    protected void onStop() {
        Log.i("sonostune", "the window stopped: " + Bridge.windowStopped());
        // profiles saved or imported while the window was open are on the icon's menu from now on (#145). Not on a worker thread: the
        // window's process ends (_exit) soon after the window is destroyed and would cut it short. It reads files and makes one call to the system.
        Shortcuts.publish(this);
        super.onStop();
    }

    /** The answer of the file picker of the backup page (#280). Any other request is somebody else's. */
    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        BackupPicker.onResult(this, requestCode, resultCode, data);
    }

    /** Reader mode (writing a tag, #145) is on only while the window is in front. */
    @Override
    protected void onPause() {
        TagWriter.stop(this);
        super.onPause();
    }

    /** The open window, or null: for the tag writer, which needs an activity to wait for a tag in. */
    static MainActivity window() {
        return current;
    }

    @Override
    protected void onDestroy() {
        MicAccess.detach(this);
        if (current == this) {
            current = null;
        }
        // a question that is gone with its window is no reason to keep a search waiting
        LocalNetworkGate.releaseAll();
        // the multicast lock goes first: a search that is still running must not keep it held
        Finder.stop();
        // cuts a message off, nothing more: the locks go when Rust has put the music back (its Awake guard), or by the timer.
        // Turning the phone does not get here (configChanges lists it), and any other destroy ends this process after the put-back.
        Speech.stop();
        ClockAlarm.detach(this);
        // before the system tells the Rust side: it keeps calling into a dead activity if it is not told (#102)
        Bridge.windowGone();
        super.onDestroy();
    }

    /**
     * The window has a speaker (the Rust side says so, from its own thread): remember it, ask about notifications if that is still
     * to do, and start the media notification for it. Not at the first launch: until a speaker is chosen there is nothing to show.
     */
    static void speakerChosen(String address, String unit) {
        MainActivity window = current;
        if (window != null) {
            window.runOnUiThread(() -> window.chosen(address, unit));
        }
    }

    private void chosen(String address, String unit) {
        String valid = LocalAddress.clean(address);
        if (valid == null || valid.isEmpty()) {
            return;
        }
        // this process is the only one that writes the saved address and its unit
        getSharedPreferences(PREFS, MODE_PRIVATE).edit().putString(PlayerService.EXTRA_ADDRESS, valid).putString(UNIT, unit == null ? "" : unit).apply();
        askForNotifications();
        startPlayer();
    }

    /**
     * The lock screen player needs the notification permission on Android 13 and newer. It is asked for when the first speaker
     * is chosen, with the reason in words, before Android's own question. A "not now" is asked once more at a later start, and
     * never a third time. The service starts either way: without the permission the buttons and the keys are left to the phone.
     */
    private void askForNotifications() {
        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        boolean allowed = Build.VERSION.SDK_INT < 33 || checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED;
        int asked = prefs.getInt(ASKED_NOTIFICATIONS, 0);
        if (!PlayerRules.askForNotifications(allowed, asked, askedThisRun)) {
            return;
        }
        askedThisRun = true;
        prefs.edit().putInt(ASKED_NOTIFICATIONS, asked + 1).apply();
        new AlertDialog.Builder(this)
                .setTitle(R.string.notifications_title)
                .setMessage(R.string.notifications_reason)
                .setPositiveButton(R.string.notifications_allow, (dialog, which) -> requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 1))
                .setNegativeButton(R.string.notifications_no, (dialog, which) -> Toast.makeText(this, R.string.notifications_declined, Toast.LENGTH_LONG).show())
                // Back or a tap outside the box is a Not now as well, and says the same
                .setOnCancelListener(dialog -> Toast.makeText(this, R.string.notifications_declined, Toast.LENGTH_LONG).show())
                .show();
    }

    /**
     * From Android 17 an app that targets it can only reach the speakers when the person allows it. Without it the search finds
     * nothing, so the question comes first, with the reason in words, before Android's own box. It is asked at every start until
     * allowed. Only an answer counts as asked: a window that is made again before the person answers shows the question again.
     * A no says what that costs and has a button to the settings.
     */
    private void askForLocalNetwork() {
        boolean allowed = Finder.localNetworkAllowed(this);
        if (!PlayerRules.askForLocalNetwork(Build.VERSION.SDK_INT, allowed, askedLocalNetworkThisRun)) {
            LocalNetworkGate.releaseAll();
            return;
        }
        localNetworkQuestion = LocalNetworkGate.expect();
        new AlertDialog.Builder(this)
                .setTitle(R.string.local_network_title)
                .setMessage(R.string.local_network_reason)
                .setPositiveButton(R.string.local_network_allow, (dialog, which) -> requestPermissions(new String[] {LOCAL_NETWORK}, ASK_LOCAL_NETWORK))
                .setNegativeButton(R.string.local_network_no, (dialog, which) -> localNetworkRefused())
                // Back or a tap outside the box is a Not now as well
                .setOnCancelListener(dialog -> localNetworkRefused())
                .show();
    }

    /**
     * The window is in front. After a box that Android cancelled, the question is shown again. After the settings, when the home
     * network is now allowed, the search that found nothing is started again (a search that waited for the question needs nothing).
     */
    @Override
    protected void onResume() {
        super.onResume();
        // the person may have switched animations off in the settings meanwhile
        Bridge.animations(animationsAllowed());
        if (askLocalNetworkAgain) {
            askLocalNetworkAgain = false;
            askForLocalNetwork();
        }
        boolean allowed = Finder.localNetworkAllowed(this);
        if (allowed && !localNetworkWasAllowed) {
            LocalNetworkGate.answered(localNetworkQuestion);
            Bridge.lookAgain();
        }
        localNetworkWasAllowed = allowed;
    }

    /** The person said no, in our box or in Android's: remember that it was asked, let a waiting search go, and say what it costs. */
    private void localNetworkRefused() {
        askedLocalNetworkThisRun = true;
        LocalNetworkGate.answered(localNetworkQuestion);
        if (isFinishing() || isDestroyed()) {
            return;
        }
        new AlertDialog.Builder(this)
                .setMessage(R.string.local_network_declined)
                .setPositiveButton(R.string.local_network_settings, (dialog, which) -> openAppSettings())
                .setNegativeButton(R.string.local_network_close, null)
                .show();
    }

    /** The app's own page in the phone's settings, where the permission can be switched on. */
    private void openAppSettings() {
        startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + getPackageName())));
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (requestCode == ASK_LOCAL_NETWORK) {
            if (grantResults.length == 0) {
                // Android cancelled its box (the window was made again, or another box came first): not an answer. The question
                // stays open, and is shown again when the window is back in front (onResume).
                askLocalNetworkAgain = true;
            } else if (grantResults[0] == PackageManager.PERMISSION_GRANTED) {
                askedLocalNetworkThisRun = true;
                localNetworkWasAllowed = true;
                LocalNetworkGate.answered(localNetworkQuestion);
            } else {
                localNetworkRefused();
            }
            return;
        }
        if (requestCode == MicAccess.REQUEST) {
            // the microphone's answer: nothing to start. An empty one was turned down unseen: not a no.
            if (MicPermission.isAnswer(grantResults.length)) {
                MicAccess.answered(this, grantResults[0] == PackageManager.PERMISSION_GRANTED);
            } else {
                MicAccess.interrupted();
            }
            return;
        }
        if (grantResults.length > 0 && grantResults[0] != PackageManager.PERMISSION_GRANTED) {
            Toast.makeText(this, R.string.notifications_declined, Toast.LENGTH_LONG).show();
        }
        // now the notification can show: start again, which only refreshes it
        startPlayer();
    }

    /**
     * Start the test notification. The speaker's address comes from the launch, once:
     * adb shell am start -n nl.itsrene.tune.debug/nl.itsrene.tune.MainActivity --es address 192.168.1.20
     * After that the app remembers it. Without an address there is nothing to ask, so nothing starts.
     */
    private void startPlayer() {
        // Any app can start this activity with an extra, so only a debug build reads it, and only a home network address counts.
        String given = null;
        String debugUnit = null;
        if (BuildConfig.DEBUG && getIntent() != null) {
            given = LocalAddress.clean(getIntent().getStringExtra(PlayerService.EXTRA_ADDRESS));
            // the unit id of that speaker, so the buttons accept it (the emulator test's fake); a phone's window gets it from the Rust side
            debugUnit = getIntent().getStringExtra(PlayerService.EXTRA_UNIT);
        }
        // This process is the only one that writes the saved address; the service gets it in the intent and keeps none.
        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        if (given != null) {
            // an address typed on the command line has no unit unless one is given: until the window picks the speaker, nothing acts on it
            prefs.edit().putString(PlayerService.EXTRA_ADDRESS, given).putString(UNIT, debugUnit == null ? "" : debugUnit.trim()).apply();
        }
        String address = given != null ? given : LocalAddress.clean(prefs.getString(PlayerService.EXTRA_ADDRESS, ""));
        if (address != null && !address.isEmpty()) {
            ContextCompat.startForegroundService(this, new Intent(this, PlayerService.class).putExtra(PlayerService.EXTRA_ADDRESS, address).putExtra(PlayerService.EXTRA_UNIT, prefs.getString(UNIT, "")));
        }
    }
}
