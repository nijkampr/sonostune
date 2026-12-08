package nl.itsrene.tune;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.view.View;
import android.widget.RemoteViews;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The home screen widget for the favourite room (the room last used): its name, what plays, play and pause, and one step
 * louder or quieter. When the room plays the TV it also has night sound and speech enhancement. A tap goes to
 * {@link PlayerService}, a foreground service in its own process, so it works with the window closed. The widget never
 * refreshes on a timer (no network call while the phone idles): it reads when it is added and after every tap. Tap the name to read again.
 */
public class FavouriteWidget extends AppWidgetProvider {
    private static final ExecutorService WORKER = Executors.newSingleThreadExecutor();

    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] ids) {
        final Context app = context.getApplicationContext();
        show(app, null);
        final PendingResult pending = goAsync();
        WORKER.execute(() -> {
            try {
                show(app, Favourite.refresh(app));
            } catch (Throwable t) {
                show(app, FavouriteStatus.unreadable());
            } finally {
                pending.finish();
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
        v.setOnClickPendingIntent(R.id.widget_room, tap(context, "now"));
        v.setOnClickPendingIntent(R.id.widget_toggle, tap(context, "toggle"));
        v.setOnClickPendingIntent(R.id.widget_louder, tap(context, "louder"));
        v.setOnClickPendingIntent(R.id.widget_quieter, tap(context, "quieter"));
        v.setOnClickPendingIntent(R.id.widget_night, tap(context, "night"));
        v.setOnClickPendingIntent(R.id.widget_speech, tap(context, "speech"));
        AppWidgetManager.getInstance(context).updateAppWidget(new ComponentName(context, FavouriteWidget.class), v);
    }

    /** A tap: start the player service with one command. A widget tap may start a foreground service. */
    private static PendingIntent tap(Context context, String command) {
        Intent intent = new Intent(context, PlayerService.class).setAction(PlayerService.ACTION_FAVOURITE).putExtra(PlayerService.EXTRA_COMMAND, command);
        // the extras do not tell two pending intents apart, so each command has its own request code
        return PendingIntent.getForegroundService(context, command.hashCode(), intent, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }
}
