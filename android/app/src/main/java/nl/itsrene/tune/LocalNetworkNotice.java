package nl.itsrene.tune;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.util.Log;

/**
 * Something that runs with the app closed (a clock rule) needs the home network, and Android 17 keeps the app off it until
 * the person allows it. The person is told in a notification, and a tap opens the app, which asks again. Without the
 * notification permission nothing can be shown; the log says so.
 */
final class LocalNetworkNotice {
    private static final String TAG = "sonostune";
    private static final String CHANNEL = "problems";
    private static final int ID = 163;

    private LocalNetworkNotice() {}

    static void post(Context context) {
        if (Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            Log.w(TAG, "the home network is not allowed and notifications are off: nobody can be told");
            return;
        }
        NotificationManager notifications = context.getSystemService(NotificationManager.class);
        if (notifications == null) {
            return;
        }
        notifications.createNotificationChannel(new NotificationChannel(CHANNEL, context.getString(R.string.problems_channel), NotificationManager.IMPORTANCE_LOW));
        PendingIntent open = PendingIntent.getActivity(context, 0, new Intent(context, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        notifications.notify(ID, new Notification.Builder(context, CHANNEL)
                .setSmallIcon(R.drawable.ic_notification)
                .setContentTitle(context.getString(R.string.local_network_notice_title))
                .setContentText(context.getString(R.string.local_network_notice_text))
                .setStyle(new Notification.BigTextStyle().bigText(context.getString(R.string.local_network_notice_text)))
                .setContentIntent(open)
                .setAutoCancel(true)
                .build());
    }
}
