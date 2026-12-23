package dev.icebreak

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.util.Log
import dev.rune.RuneView

/**
 * The service that keeps the process, and so Icebreak's connections, while
 * the app is in the background, locked away or swiped from the recent apps:
 * its quiet permanent notification is all it shows. It runs while someone is
 * signed in and wants notifications, which Rust decides
 * (`android_background.rs`), holds no lock and does nothing of its own. See
 * docs/client/background.md.
 */
class MessageService : Service() {
    /** The permanent notification's words. */
    private data class Notice(val channel: String, val title: String, val text: String)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        starting = false
        // Owed to `startForegroundService` even where it's no longer wanted.
        val foreground = foreground(wanted)
        if (wanted == null || !foreground) {
            finish()
        } else {
            running = this
        }
        // Without the app's Rust side there is nothing to keep, so the system
        // doesn't bring the service back.
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        if (running === this) running = null
        super.onDestroy()
    }

    /** With the activity gone, Rune hears of no trimming: the service does. */
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (RuneView.hostInBackground && level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) {
            memoryShort()
            pumpHost()
        }
    }

    private fun foreground(notice: Notice?): Boolean {
        val notification = notification(notice)
        return try {
            // `specialUse` is Android 14's; before it, the manifest's type is
            // read and no more is asked.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                startForeground(
                    NOTIFICATION,
                    notification,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE,
                )
            } else {
                startForeground(NOTIFICATION, notification)
            }
            true
        } catch (error: RuntimeException) {
            // Refused where the app isn't in front any more.
            Log.w(TAG, "the background connection's service could not go to the foreground", error)
            false
        }
    }

    private fun notification(notice: Notice?): Notification {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        // Low, not minimum: a minimum channel makes the system add a notice of
        // its own that the app runs in the background.
        val channel = NotificationChannel(
            CHANNEL,
            notice?.channel ?: "Icebreak",
            NotificationManager.IMPORTANCE_LOW,
        )
        channel.setShowBadge(false)
        manager.createNotificationChannel(channel)
        val builder = Notification.Builder(this, CHANNEL)
            .setSmallIcon(ICON)
            .setContentTitle(notice?.title ?: "Icebreak")
            .setContentText(notice?.text)
            .setCategory(Notification.CATEGORY_SERVICE)
            // Never bundled with the call's notification or a message's.
            .setGroup(CHANNEL)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setShowWhen(false)
            // Nothing to see on a locked screen.
            .setVisibility(Notification.VISIBILITY_SECRET)
        packageManager.getLaunchIntentForPackage(packageName)?.let {
            builder.setContentIntent(PendingIntent.getActivity(this, 0, it, FLAGS))
        }
        return builder.build()
    }

    private fun finish() {
        stopForeground(STOP_FOREGROUND_REMOVE)
        if (running === this) running = null
        stopSelf()
    }

    companion object {
        private const val TAG = "icebreak"
        private const val CHANNEL = "background"
        private const val NOTIFICATION = 7103
        private const val FLAGS = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT

        /** The status bar's own speech bubble: the APK has no drawables of its own. */
        private val ICON = android.R.drawable.stat_notify_chat

        @SuppressLint("StaticFieldLeak") // The application's, which lives as long as the process.
        private lateinit var context: Context
        private val main = Handler(Looper.getMainLooper())
        private val pumping = Runnable { RuneView.pumpBackgroundHost() }

        // Read and written on the main thread alone.
        private var wanted: Notice? = null
        private var running: MessageService? = null
        private var starting = false

        fun attach(application: Context) {
            context = application
        }

        /** Whether the service keeps the process now. */
        val keeping: Boolean
            get() = running != null

        /** Keeps the connection behind this notification; Rust calls this from any thread. */
        @JvmStatic
        fun keep(channel: String, title: String, text: String) {
            main.post {
                val notice = Notice(channel, title, text)
                wanted = notice
                val service = running
                if (service != null) {
                    service.foreground(notice)
                } else if (!starting) {
                    start()
                }
            }
        }

        private fun start() {
            try {
                context.startForegroundService(Intent(context, MessageService::class.java))
                starting = true
            } catch (error: RuntimeException) {
                // Not allowed from the background; asked again once in front.
                Log.w(TAG, "the background connection's service could not start", error)
            }
        }

        /** Stops keeping it, and ends a runtime left running for it alone. */
        @JvmStatic
        fun release() {
            main.post {
                wanted = null
                running?.finish()
                RuneView.destroyBackgroundHost()
            }
        }

        /**
         * Runs what was handed to the window while no activity shows it: with
         * one, its view's own wake does. Rust calls this from any thread.
         */
        @JvmStatic
        fun pumpHost() {
            if (!RuneView.hostInBackground) return
            main.removeCallbacks(pumping)
            main.post(pumping)
        }

        @JvmStatic
        private external fun memoryShort()
    }
}
