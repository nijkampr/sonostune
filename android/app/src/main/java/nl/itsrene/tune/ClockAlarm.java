package nl.itsrene.tune;

import android.app.Activity;
import android.app.AlarmManager;
import android.app.PendingIntent;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.util.Log;
import android.widget.Toast;

import androidx.appcompat.app.AlertDialog;

import java.io.File;
import java.lang.ref.WeakReference;
import java.time.ZonedDateTime;

/**
 * The phone's side of the clock rules (#88): one alarm for the next minute a rule starts or ends, and the short job
 * when it goes off. Which rule does what is decided in Rust; this only sets alarms and asks Rust to make the
 * speaker match the rules at one minute (see {@link ClockSchedule} for the decisions, which have tests).
 */
final class ClockAlarm {
    static final String ACTION_FIRE = "nl.itsrene.tune.CLOCK_FIRE";
    static final String EXTRA_MINUTE = "minute";
    /** Debug builds only: use the minute as given, not the time it is now (for the emulator test). */
    static final String EXTRA_AS_GIVEN = "as_given";
    private static final String TAG = "sonostune";
    private static final String PREFS = "clock";
    private static final String ASKED = "asked_exact";
    private static final int REQUEST = 88;

    private static volatile Context app;
    private static volatile WeakReference<Activity> window = new WeakReference<>(null);

    private ClockAlarm() {}

    /** The window is created: alarms can be set, and the question can be shown. The chain is set again, for an app that was just updated. */
    static void attach(Activity activity) {
        app = activity.getApplicationContext();
        window = new WeakReference<>(activity);
        final Context context = app;
        new Thread(() -> reschedule(context), "clock-refresh").start();
    }

    static void detach(Activity activity) {
        if (window.get() == activity) {
            window = new WeakReference<>(null);
        }
    }

    /** The settings folder, the same one the window's process gives the Rust side. */
    static String configDir(Context context) {
        return new File(context.getFilesDir(), "sonostune").getPath();
    }

    static boolean exactAllowed(Context context) {
        AlarmManager alarms = context.getSystemService(AlarmManager.class);
        return ClockSchedule.canUseExact(Build.VERSION.SDK_INT, alarms != null && (Build.VERSION.SDK_INT < 31 || alarms.canScheduleExactAlarms()));
    }

    /** Set the alarm for the next edge, or take it away when there are no clock rules. True when there is one. Reads files: not on the main thread. */
    static boolean reschedule(Context context) {
        AlarmManager alarms = context.getSystemService(AlarmManager.class);
        if (alarms == null) {
            return false;
        }
        ZonedDateTime now = ZonedDateTime.now();
        // the access is looked at every time: when it was taken away, the alarm is set the inexact way
        String answer = Bridge.clockEdges(configDir(context), now.getHour() * 60 + now.getMinute());
        ClockSchedule.Plan plan = ClockSchedule.nextOrRetry(ClockSchedule.edges(answer), ClockSchedule.retry(answer), now, exactAllowed(context));
        if (plan == null) {
            alarms.cancel(pending(context, 0));
            Log.i(TAG, "clock rules: no alarm");
            return false;
        }
        PendingIntent pending = pending(context, plan.minute);
        try {
            if (plan.exact) {
                alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, plan.atMillis, pending);
            } else {
                alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, plan.atMillis, pending);
            }
        } catch (SecurityException e) {
            // the access was taken away between the check and the call
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, plan.atMillis, pending);
        }
        Log.i(TAG, "clock rules: next alarm for " + (plan.minute < 0 ? "a new try" : "minute " + plan.minute) + (plan.exact ? " (exact)" : " (may be late)"));
        return true;
    }

    private static PendingIntent pending(Context context, int minute) {
        Intent intent = new Intent(context, ClockReceiver.class).setAction(ACTION_FIRE).putExtra(EXTRA_MINUTE, minute);
        return PendingIntent.getBroadcast(context, REQUEST, intent, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    /**
     * The alarm went off. The next one is set first, so a job that is cut short never breaks the chain; then Rust
     * makes the speaker match the rules, once. Whatever it could not do is kept there, for the next time the app opens.
     */
    static void fire(Context context, int scheduled, boolean asGiven) {
        reschedule(context);
        if (!Finder.localNetworkAllowed(context)) {
            // Android 17 keeps the app off the home network until the person allows it: the speaker can't be reached, so tell them
            Log.w(TAG, "clock rules: the home network is not allowed, so nothing was applied");
            LocalNetworkNotice.post(context);
            return;
        }
        ZonedDateTime clock = ZonedDateTime.now();
        int now = clock.getHour() * 60 + clock.getMinute();
        int minute = asGiven && scheduled >= 0 ? scheduled : ClockSchedule.minuteToApply(scheduled, now);
        Log.i(TAG, "clock rules: " + Bridge.clockApply(configDir(context), minute));
    }

    /** True when alarms may come up to an hour late (Android 12 and newer, access not given). Asked by the window. */
    static boolean mayBeLate() {
        Context context = app;
        return context != null && !exactAllowed(context);
    }

    /**
     * The window changed the rules (called from the Rust side). Set the alarm again, and on the first clock rule
     * explain why Android's "Alarms &amp; reminders" access is wanted, before sending the person to it.
     */
    static void rulesChanged() {
        final Context context = app;
        if (context == null) {
            return;
        }
        new Thread(() -> {
            boolean hasRules = reschedule(context);
            final SharedPreferences prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
            if (!ClockSchedule.shouldAsk(hasRules, exactAllowed(context), prefs.getBoolean(ASKED, false), Build.VERSION.SDK_INT)) {
                return;
            }
            final Activity activity = window.get();
            if (activity == null) {
                return;
            }
            prefs.edit().putBoolean(ASKED, true).apply();
            activity.runOnUiThread(() -> ask(activity));
        }, "clock-rules").start();
    }

    private static void ask(final Activity activity) {
        if (activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        new AlertDialog.Builder(activity)
                .setTitle(R.string.clock_ask_title)
                .setMessage(R.string.clock_ask_message)
                .setPositiveButton(R.string.clock_ask_open, (dialog, which) -> openSettings(activity))
                .setNegativeButton(R.string.clock_ask_not_now, (dialog, which) -> Toast.makeText(activity, R.string.clock_late_toast, Toast.LENGTH_LONG).show())
                .show();
    }

    private static void openSettings(Activity activity) {
        Uri here = Uri.parse("package:" + activity.getPackageName());
        try {
            activity.startActivity(new Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, here));
        } catch (ActivityNotFoundException e) {
            activity.startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, here));
        }
    }
}
