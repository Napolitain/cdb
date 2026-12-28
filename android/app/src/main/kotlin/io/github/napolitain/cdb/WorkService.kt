package io.github.napolitain.cdb

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import android.os.PowerManager

/** Keeps the phone awake and the app alive while photos are copied, even with the screen off. */
class WorkService : Service() {
    private lateinit var awake: PowerManager.WakeLock
    private val follow: (State) -> Unit = { state ->
        if (state.working) {
            getSystemService(NotificationManager::class.java).notify(ID, notification(state))
        } else {
            stopSelf()
        }
    }

    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(CHANNEL, getString(R.string.work), NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
        awake = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "cdb:work")
        awake.acquire(LONGEST)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // Always first, even if the work is over already, because Android insists on it.
        startForeground(ID, notification(host.state), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        if (intent?.action == STOP) host.stop()
        host.listen(follow)
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        host.ignore(follow)
        if (awake.isHeld) awake.release()
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun notification(state: State): Notification {
        val flags = PendingIntent.FLAG_IMMUTABLE
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), flags)
        val stop = PendingIntent.getService(this, 1, Intent(this, WorkService::class.java).setAction(STOP), flags)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.notification)
            .setContentTitle(getString(R.string.work))
            .setContentText(state.photos.firstOrNull()?.name)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .addAction(Notification.Action.Builder(null, getString(R.string.stop), stop).build())
            .build()
    }

    companion object {
        private const val CHANNEL = "work"
        private const val ID = 1
        private const val STOP = "stop"
        private const val LONGEST = 12 * 60 * 60 * 1000L

        /** Starts it if photos are being taken. It stops by itself when that ends. */
        fun start(context: Context, state: State) {
            if (state.working) context.startForegroundService(Intent(context, WorkService::class.java))
        }
    }
}
