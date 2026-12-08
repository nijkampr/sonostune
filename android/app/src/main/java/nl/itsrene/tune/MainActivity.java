package nl.itsrene.tune;

import android.Manifest;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;

import androidx.core.content.ContextCompat;

import com.google.androidgamesdk.GameActivity;

/** The window. All the work happens in the Rust library named in the manifest. */
public class MainActivity extends GameActivity {
    static {
        System.loadLibrary("sonostune_android");
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // The notification needs this on Android 13 and newer. The service starts either way: without it
        // the service still runs, only the notification is hidden.
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 1);
        }
        startPlayer();
    }

    @Override
    protected void onDestroy() {
        // before the system tells the Rust side: it keeps calling into a dead activity if it is not told (#102)
        Bridge.windowGone();
        super.onDestroy();
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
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
        boolean haveAddress = given != null || !PlayerService.savedAddress(this).isEmpty();
        if (haveAddress) {
            Intent intent = new Intent(this, PlayerService.class);
            if (given != null) {
                intent.putExtra(PlayerService.EXTRA_ADDRESS, given);
            }
            ContextCompat.startForegroundService(this, intent);
        }
    }
}
