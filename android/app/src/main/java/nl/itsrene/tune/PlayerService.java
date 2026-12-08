package nl.itsrene.tune;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ServiceInfo;
import android.os.IBinder;

import androidx.core.app.NotificationCompat;
import androidx.core.app.ServiceCompat;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * A test notification that shows what is playing and has a Pause button. It is a foreground service of type
 * mediaPlayback, so it keeps running when the window is gone. Every call into Rust runs on one worker thread.
 */
public class PlayerService extends Service {
    static final String EXTRA_ADDRESS = "address";
    private static final String ACTION_PAUSE = "nl.itsrene.tune.PAUSE";
    private static final String ACTION_REFRESH = "nl.itsrene.tune.REFRESH";
    private static final String ACTION_STOP = "nl.itsrene.tune.STOP";
    private static final String CHANNEL = "player";
    private static final int NOTIFICATION = 1;
    private static final String PREFS = "player";

    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private NotificationManager notifications;

    /** The saved address, if there is one. */
    static String savedAddress(Context context) {
        return context.getSharedPreferences(PREFS, MODE_PRIVATE).getString(EXTRA_ADDRESS, "");
    }

    @Override
    public void onCreate() {
        super.onCreate();
        notifications = getSystemService(NotificationManager.class);
        notifications.createNotificationChannel(new NotificationChannel(CHANNEL, getString(R.string.player_channel), NotificationManager.IMPORTANCE_LOW));
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        String given = intent == null ? null : intent.getStringExtra(EXTRA_ADDRESS);
        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        if (given != null && !given.trim().isEmpty()) {
            prefs.edit().putString(EXTRA_ADDRESS, given.trim()).apply();
        }
        final String address = prefs.getString(EXTRA_ADDRESS, "");
        // Android wants the notification within seconds of the start, before any network call
        ServiceCompat.startForeground(this, NOTIFICATION, build(new NowStatus("", "sonostune", "Asking the speaker...", false, false)), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        if (ACTION_STOP.equals(action)) {
            stopSelf();
            return START_NOT_STICKY;
        }
        final boolean pause = ACTION_PAUSE.equals(action);
        worker.execute(() -> {
            if (address.isEmpty()) {
                show(NowStatus.noAddress());
                return;
            }
            if (pause) {
                // the person pressed Pause: that is the one change this spike makes to a speaker
                NowStatus result = NowStatus.fromJson(Bridge.pause(address));
                if (result.failed) {
                    show(result);
                    return;
                }
            }
            show(NowStatus.fromJson(Bridge.now(address)));
        });
        // if the system ends the service, do not restart it blind: the person starts it again
        return START_NOT_STICKY;
    }

    private void show(NowStatus status) {
        notifications.notify(NOTIFICATION, build(status));
    }

    private Notification build(NowStatus status) {
        NotificationCompat.Builder b = new NotificationCompat.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setContentTitle(status.title)
                .setContentText(status.text)
                .setSubText(status.room.isEmpty() ? null : status.room)
                .setOnlyAlertOnce(true)
                .setOngoing(true)
                .setCategory(NotificationCompat.CATEGORY_TRANSPORT);
        if (status.canPause) {
            b.addAction(android.R.drawable.ic_media_pause, getString(R.string.player_pause), action(ACTION_PAUSE));
        }
        b.addAction(0, getString(R.string.player_refresh), action(ACTION_REFRESH));
        b.addAction(0, getString(R.string.player_stop), action(ACTION_STOP));
        return b.build();
    }

    private PendingIntent action(String name) {
        Intent intent = new Intent(this, PlayerService.class).setAction(name);
        return PendingIntent.getService(this, name.hashCode(), intent, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    @Override
    public void onDestroy() {
        worker.shutdown();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
