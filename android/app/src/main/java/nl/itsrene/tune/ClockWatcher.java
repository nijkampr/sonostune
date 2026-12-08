package nl.itsrene.tune;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.util.Log;

/**
 * Sets the clock rules' alarm again when something made the system forget it or move it (#88): the phone started,
 * the app was updated, the time or the time zone changed, or the "Alarms &amp; reminders" access was given or taken away.
 * It only sets the alarm. It applies nothing: a rule whose time went by while the phone was off is not applied late.
 */
public final class ClockWatcher extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        final Context app = context.getApplicationContext();
        final String action = intent == null ? "" : String.valueOf(intent.getAction());
        final PendingResult result = goAsync();
        new Thread(() -> {
            try {
                Log.i("sonostune", "clock rules: setting the alarm again (" + action + ")");
                ClockAlarm.reschedule(app);
            } catch (Throwable t) {
                Log.w("sonostune", "clock rules: could not set the alarm", t);
            } finally {
                result.finish();
            }
        }, "clock-watch").start();
    }
}
