package nl.itsrene.tune;

import android.Manifest;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.KeyEvent;

import androidx.core.content.ContextCompat;

import com.google.androidgamesdk.GameActivity;

/** The window. All the work happens in the Rust library named in the manifest. */
public class MainActivity extends GameActivity {
    private static final String PREFS = "player";
    /** Debug builds only: {@code --ez no_multicast_lock true} searches without the multicast lock, to see what it changes. */
    private static final String EXTRA_NO_LOCK = "no_multicast_lock";
    /** Debug builds only: ask for the microphone at launch (see {@link #askMicWhenToldTo}). */
    private static final String EXTRA_ASK_MIC = "ask_mic";

    static {
        System.loadLibrary("sonostune_android");
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        // before the Rust side starts: its search asks for the lock, the announcements and the network state
        Finder.start(this, BuildConfig.DEBUG && getIntent() != null && getIntent().getBooleanExtra(EXTRA_NO_LOCK, false));
        // the clock rules' alarm (#88): the window can set it, and the question for the exact-alarm access is shown here
        ClockAlarm.attach(this);
        // the microphone's question and settings page (#38)
        MicAccess.attach(this);
        // before the Rust side starts, so its first frame is drawn at the phone's text size
        Bridge.textScale(getResources().getConfiguration().fontScale);
        // before the Rust side starts: a destroy that comes early is then still counted as this window's (#102)
        Bridge.windowCreated();
        super.onCreate(savedInstanceState);
        // The notification needs this on Android 13 and newer. The service starts either way: without it
        // the service still runs, only the notification is hidden.
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 1);
        }
        askMicWhenToldTo(getIntent());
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
        int direction = VolumeKeys.direction(event.getKeyCode());
        if (direction != 0) {
            if (event.getAction() == KeyEvent.ACTION_DOWN) {
                // a key held down repeats: every repeat is a press, and the Rust side folds them into one change
                tookVolumeKey = Bridge.volumeKey(direction);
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
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        MicAccess.detach(this);
        // the multicast lock goes first: a search that is still running must not keep it held
        Finder.stop();
        ClockAlarm.detach(this);
        // before the system tells the Rust side: it keeps calling into a dead activity if it is not told (#102)
        Bridge.windowGone();
        super.onDestroy();
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (requestCode == MicAccess.REQUEST) {
            // the microphone's answer: nothing to start
            MicAccess.answered(this, grantResults.length > 0 && grantResults[0] == PackageManager.PERMISSION_GRANTED);
            return;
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
        if (BuildConfig.DEBUG && getIntent() != null) {
            given = LocalAddress.clean(getIntent().getStringExtra(PlayerService.EXTRA_ADDRESS));
        }
        // This process is the only one that writes the saved address; the service gets it in the intent and keeps none.
        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        if (given != null) {
            prefs.edit().putString(PlayerService.EXTRA_ADDRESS, given).apply();
        }
        String address = given != null ? given : LocalAddress.clean(prefs.getString(PlayerService.EXTRA_ADDRESS, ""));
        if (address != null && !address.isEmpty()) {
            ContextCompat.startForegroundService(this, new Intent(this, PlayerService.class).putExtra(PlayerService.EXTRA_ADDRESS, address));
        }
    }
}
