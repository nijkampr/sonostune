package nl.itsrene.tune;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import java.util.concurrent.atomic.AtomicBoolean;

/**
 * The alarm for a clock rule (#88). It runs in the service's process (the manifest), which the window closing does
 * not end. The short job is on its own thread; the system is told it is done at the latest after {@link #LIMIT_MS},
 * because a broadcast that takes too long is cut off. Whatever is cut off is safe: the speaker's note is kept before
 * any change, and the next open of the app puts it back (src/app/clock.rs).
 */
public final class ClockReceiver extends BroadcastReceiver {
    private static final long LIMIT_MS = 9_000;

    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null || !ClockAlarm.ACTION_FIRE.equals(intent.getAction())) {
            return;
        }
        final Context app = context.getApplicationContext();
        final int scheduled = intent.getIntExtra(ClockAlarm.EXTRA_MINUTE, -1);
        final boolean asGiven = BuildConfig.DEBUG && intent.getBooleanExtra(ClockAlarm.EXTRA_AS_GIVEN, false);
        final PendingResult result = goAsync();
        final AtomicBoolean finished = new AtomicBoolean();
        final Runnable finish = () -> {
            if (finished.compareAndSet(false, true)) {
                result.finish();
            }
        };
        new Handler(Looper.getMainLooper()).postDelayed(finish, LIMIT_MS);
        new Thread(() -> {
            try {
                ClockAlarm.fire(app, scheduled, asGiven);
            } catch (Throwable t) {
                Log.w("sonostune", "clock rules: the job failed", t);
            } finally {
                finish.run();
            }
        }, "clock-fire").start();
    }
}
