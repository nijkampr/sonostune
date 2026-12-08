package nl.itsrene.tune;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.view.View;
import android.widget.RemoteViews;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.Supplier;

/**
 * The home screen widget for the favourite room (the room last used): its name, what plays, play and pause, and one step
 * louder or quieter. When the room plays the TV it also has night sound and speech enhancement. A tap is a broadcast to this
 * receiver, which runs in the player's process, so it works with the window closed and posts no notification. The widget never
 * refreshes on a timer (no network call while the phone idles): it reads when it is added and after every tap. Tap the text under the name to read again, and the name to open the app.
 */
public class FavouriteWidget extends AppWidgetProvider {
    /** A tap: the command for the favourite room is in {@link #EXTRA_COMMAND}. */
    static final String ACTION_TAP = "nl.itsrene.tune.FAVOURITE";
    static final String EXTRA_COMMAND = "command";
    /** Like {@link ClockReceiver}: a broadcast that takes too long is cut off, so the system is told it is done by then at the latest. */
    private static final long LIMIT_MS = 9_000;
    private static final ExecutorService WORKER = Executors.newSingleThreadExecutor();

    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent != null && ACTION_TAP.equals(intent.getAction())) {
            final Context app = context.getApplicationContext();
            final String word = intent.getStringExtra(EXTRA_COMMAND) == null ? "now" : intent.getStringExtra(EXTRA_COMMAND);
            guarded(app, () -> Favourite.act(app, word));
            return;
        }
        super.onReceive(context, intent);
    }

    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] ids) {
        final Context app = context.getApplicationContext();
        show(app, null);
        guarded(app, () -> Favourite.refresh(app));
    }

    /**
     * Run {@code job} on the worker and tell the system when it is done, or after {@link #LIMIT_MS} at the latest. A job that is cut
     * off this way shows that the speaker did not answer, unless the job has drawn its own answer by then. A job that had not started
     * when the limit passed never starts (a tap must not press a button the person was told did not work). If a job that is running
     * ends later, its own answer is drawn then.
     */
    private void guarded(final Context app, final Supplier<FavouriteStatus> job) {
        final PendingResult pending = goAsync();
        final AtomicBoolean finished = new AtomicBoolean();
        // one lock for the two sides, so "answered" and "gave up" cannot both be decided
        final Object decision = new Object();
        final boolean[] state = new boolean[2]; // [0] drawn an answer, [1] gave up
        final Runnable finish = () -> {
            if (finished.compareAndSet(false, true)) {
                pending.finish();
            }
        };
        new Handler(Looper.getMainLooper()).postDelayed(() -> {
            synchronized (decision) {
                if (!state[0]) {
                    state[1] = true;
                    Log.w("sonostune", "widget: the speaker did not answer in time");
                    show(app, FavouriteStatus.timedOut());
                }
            }
            finish.run();
        }, LIMIT_MS);
        WORKER.execute(() -> {
            try {
                synchronized (decision) {
                    if (state[1]) {
                        return;
                    }
                }
                FavouriteStatus answer;
                try {
                    answer = job.get();
                } catch (Throwable t) {
                    // a panic in the Rust library arrives here as an exception: say so, and keep the app alive
                    answer = FavouriteStatus.unreadable();
                }
                synchronized (decision) {
                    state[0] = true;
                    show(app, answer);
                }
            } finally {
                finish.run();
            }
        });
    }

    /** Draw the widget: the state, or "asking" while there is none yet (null). */
    static void show(Context context, FavouriteStatus s) {
        RemoteViews v = new RemoteViews(context.getPackageName(), R.layout.widget_favourite);
        boolean controls = s != null && !s.failed;
        v.setTextViewText(R.id.widget_room, s == null || s.room.isEmpty() ? context.getString(R.string.app_name) : s.room);
        v.setTextViewText(R.id.widget_title, s == null ? context.getString(R.string.widget_asking) : s.title);
        v.setTextViewText(R.id.widget_text, s == null ? "" : s.text);
        v.setViewVisibility(R.id.widget_controls, controls ? View.VISIBLE : View.GONE);
        v.setViewVisibility(R.id.widget_toggle, controls && s.showToggle ? View.VISIBLE : View.GONE);
        v.setViewVisibility(R.id.widget_sound, controls && s.showSound ? View.VISIBLE : View.GONE);
        if (controls) {
            v.setTextViewText(R.id.widget_toggle, context.getString(s.playing ? R.string.widget_pause : R.string.widget_play));
            if (s.showSound) {
                v.setTextViewText(R.id.widget_night, context.getString(s.night ? R.string.widget_night_on : R.string.widget_night_off));
                v.setTextViewText(R.id.widget_speech, context.getString(s.speech ? R.string.widget_speech_on : R.string.widget_speech_off));
            }
        }
        // The room's name opens the app. So does the card when only the app can fix it (no room picked, or another room at that address).
        // Any other failure (the speaker does not answer) keeps a "try again" tap that reads again, and so does a card with a state.
        PendingIntent open = openApp(context);
        PendingIntent read = s != null && s.failed && s.opensApp ? open : tap(context, "now");
        v.setOnClickPendingIntent(R.id.widget_root, read);
        v.setOnClickPendingIntent(R.id.widget_room, open);
        v.setOnClickPendingIntent(R.id.widget_title, read);
        v.setOnClickPendingIntent(R.id.widget_text, read);
        // the button sends the word on its label (play or pause), never a blind toggle
        v.setOnClickPendingIntent(R.id.widget_toggle, tap(context, s == null ? "now" : s.playWord()));
        v.setOnClickPendingIntent(R.id.widget_louder, tap(context, "louder"));
        v.setOnClickPendingIntent(R.id.widget_quieter, tap(context, "quieter"));
        // like play and pause: the word says which way it goes, from what was drawn
        v.setOnClickPendingIntent(R.id.widget_night, tap(context, s != null && s.showSound ? s.nightWord() : "now"));
        v.setOnClickPendingIntent(R.id.widget_speech, tap(context, s != null && s.showSound ? s.speechWord() : "now"));
        AppWidgetManager.getInstance(context).updateAppWidget(new ComponentName(context, FavouriteWidget.class), v);
    }

    /** Open the app's window. */
    private static PendingIntent openApp(Context context) {
        return PendingIntent.getActivity(context, 0, new Intent(context, MainActivity.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    /** A tap: a broadcast to this receiver with one command. Not exported, so no other app can press the buttons. */
    private static PendingIntent tap(Context context, String command) {
        Intent intent = new Intent(context, FavouriteWidget.class).setAction(ACTION_TAP).putExtra(EXTRA_COMMAND, command);
        // the extras do not tell two pending intents apart, so each command has its own request code
        return PendingIntent.getBroadcast(context, command.hashCode(), intent, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }
}
