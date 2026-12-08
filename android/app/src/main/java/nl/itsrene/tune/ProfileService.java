package nl.itsrene.tune;

import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.util.Log;
import android.widget.Toast;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Applies a profile from a long-press shortcut or an NFC tag (#145) and says what happened in a short message. It runs in the player's
 * process (the manifest), which closing the window does not end, so it works with the app closed. Not exported: only {@link ProfileActivity}
 * and {@link TagActivity}, which check what they were given, start it. It changes settings, never playback.
 */
public class ProfileService extends Service {
    static final String SHORTCUT = "shortcut";
    static final String TAG = "tag";
    private static final String EXTRA_KIND = "kind";
    private static final String EXTRA_VALUE = "value";
    private static final ExecutorService WORKER = Executors.newSingleThreadExecutor();
    private final Handler main = new Handler(Looper.getMainLooper());

    /** {@code value} is a profile's name for a shortcut, and the link on the tag for a tag. */
    static void start(Context from, String kind, String value) {
        from.startService(new Intent(from, ProfileService.class).putExtra(EXTRA_KIND, kind).putExtra(EXTRA_VALUE, value));
    }

    @Override
    public int onStartCommand(Intent intent, int flags, final int startId) {
        final String kind = intent == null ? null : intent.getStringExtra(EXTRA_KIND);
        final String value = intent == null ? null : intent.getStringExtra(EXTRA_VALUE);
        final Context app = getApplicationContext();
        WORKER.execute(() -> {
            String said;
            try {
                said = kind == null || value == null ? null : SHORTCUT.equals(kind) ? Favourite.profile(app, value) : TAG.equals(kind) ? Favourite.tag(app, value) : null;
            } catch (Throwable t) {
                // a panic in the Rust library arrives here as an exception
                said = null;
            }
            // the profile's name and the link are not logged
            Log.i("sonostune", "profile from " + kind + ": " + (said == null ? "no answer" : "answered"));
            final String line = said == null ? ProfileResult.say(null) : said;
            main.post(() -> {
                Toast.makeText(app, line, Toast.LENGTH_LONG).show();
                stopSelf(startId);
            });
        });
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
