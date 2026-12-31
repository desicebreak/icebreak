package dev.icebreak

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Person
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.util.Log
import dev.icebreak.mobile.R

/**
 * The service a call runs under, so it goes on while the app is in the
 * background or the phone is locked: its notification (mute, leave, tap to
 * return), the call's audio ([CallAudio]) and the locks it needs. It exists
 * only while there's a call. Rust drives it (`android_call.rs`), from any
 * thread; everything here runs on the main one.
 */
class CallService : Service() {
    /** A call as Rust tells it, with the words to show it in. */
    private data class Shown(
        val name: String,
        val status: String,
        val muted: Boolean,
        val connected: Boolean,
        /** The channel's name, Mute or Unmute, and Leave. */
        val labels: Array<String>,
    )

    private var audio: CallAudio? = null
    private var wake: PowerManager.WakeLock? = null
    private var wifi: WifiManager.WifiLock? = null
    private var proximity: PowerManager.WakeLock? = null
    private var since = 0L
    private var lastStart = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStart = startId
        val call = shown
        when (intent?.action) {
            MUTE -> if (call != null) callAction(PRESS_MUTE) else stopSelf(startId)
            LEAVE -> if (call != null) callAction(PRESS_LEAVE) else stopSelf(startId)
            START -> {
                starting = false
                // Owed to `startForegroundService` even for a call already over.
                val foreground = foreground(call)
                if (call == null || !foreground) {
                    finish()
                } else {
                    running = this
                    hold()
                }
            }
            else -> stopSelf(startId)
        }
        return START_NOT_STICKY
    }

    /** Swiped away from the recent apps: the call goes with the app. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        if (shown != null) callAction(PRESS_LEAVE)
        shown = null
        finish()
    }

    override fun onDestroy() {
        release()
        if (running === this) running = null
        super.onDestroy()
    }

    /**
     * The microphone's type where recording is allowed, else playback's, to
     * listen; and the screen's while that is shared.
     */
    private fun foreground(call: Shown?): Boolean {
        val notification = notification(call)
        return try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val records = checkSelfPermission(Manifest.permission.RECORD_AUDIO) ==
                    PackageManager.PERMISSION_GRANTED
                val type = if (records) {
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
                } else {
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
                }
                val screen = if (sharing) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION else 0
                startForeground(NOTIFICATION, notification, type or screen)
            } else {
                startForeground(NOTIFICATION, notification)
            }
            true
        } catch (error: RuntimeException) {
            // Refused where the app isn't in front any more.
            Log.w(TAG, "the call's service could not go to the foreground", error)
            false
        }
    }

    /** Starts the audio and takes the locks, once a call. */
    private fun hold() {
        if (audio != null) return
        val power = getSystemService(Context.POWER_SERVICE) as PowerManager
        wake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "icebreak:call").apply {
            setReferenceCounted(false)
            acquire()
        }
        val wireless = applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager
        // Low latency holds only with the screen on; before Android 14 the
        // high-performance lock still works with it off.
        @Suppress("DEPRECATION")
        val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            WifiManager.WIFI_MODE_FULL_LOW_LATENCY
        } else {
            WifiManager.WIFI_MODE_FULL_HIGH_PERF
        }
        wifi = wireless.createWifiLock(mode, "icebreak:call").apply {
            setReferenceCounted(false)
            acquire()
        }
        if (power.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK)) {
            proximity = power.newWakeLock(
                PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK,
                "icebreak:call-ear",
            ).apply { setReferenceCounted(false) }
        }
        audio = CallAudio(this, ::routed) { held -> callAction(if (held) FOCUS_LOST else FOCUS_GAINED) }
            .also { it.start() }
    }

    /** Where the call is heard changed: the screen goes off at the ear only on the earpiece. */
    private fun routed() {
        val audio = audio ?: return
        val routes = audio.routes()
        val current = audio.current()
        val ear = routes.any { it.id == current && it.kind == CallAudio.EARPIECE }
        proximity?.let {
            if (ear && !it.isHeld) it.acquire() else if (!ear && it.isHeld) it.release()
        }
        callRoutes(
            routes.map { it.id }.toIntArray(),
            routes.map { it.kind }.toIntArray(),
            routes.map { it.name }.toTypedArray(),
            current,
        )
    }

    private fun release() {
        audio?.stop()
        audio = null
        for (lock in listOf(wake, proximity)) lock?.let { if (it.isHeld) it.release() }
        wifi?.let { if (it.isHeld) it.release() }
        wake = null
        proximity = null
        wifi = null
    }

    /** Lets everything go at once, without waiting for the system to destroy the service. */
    private fun finish() {
        release()
        since = 0L
        stopForeground(STOP_FOREGROUND_REMOVE)
        if (running === this) running = null
        stopSelf(lastStart)
    }

    private fun refresh() {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        manager.notify(NOTIFICATION, notification(shown))
    }

    private fun notification(call: Shown?): Notification {
        val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val label = call?.labels?.get(0) ?: "Calls"
        // Low: it's there to be used, and must not sound over the call.
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, label, NotificationManager.IMPORTANCE_LOW),
        )
        val builder = Notification.Builder(this, CHANNEL)
            .setSmallIcon(ICON)
            .setContentTitle(call?.name ?: label)
            .setContentText(call?.status)
            .setCategory(Notification.CATEGORY_CALL)
            // A group of its own: Android bundles ungrouped notifications, and a
            // collapsed bundle hides Mute and Hang up.
            .setGroup(CHANNEL)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
        packageManager.getLaunchIntentForPackage(packageName)?.let {
            builder.setContentIntent(PendingIntent.getActivity(this, 0, it, FLAGS))
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        }
        if (call == null) return builder.build()
        if (call.connected) {
            if (since == 0L) since = System.currentTimeMillis()
        }
        if (since != 0L) builder.setWhen(since).setUsesChronometer(true).setShowWhen(true)
        val mute = action(call.labels[1], press(MUTE))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            // The system's call notification, with its own hang-up button.
            val person = Person.Builder().setName(call.name).setImportant(true).build()
            builder.setStyle(Notification.CallStyle.forOngoingCall(person, press(LEAVE)))
            builder.addAction(mute)
        } else {
            builder.addAction(mute).addAction(action(call.labels[2], press(LEAVE)))
        }
        return builder.build()
    }

    private fun press(action: String): PendingIntent {
        val intent = Intent(this, CallService::class.java).setAction(action)
        return PendingIntent.getService(this, 0, intent, FLAGS)
    }

    private fun action(label: String, intent: PendingIntent): Notification.Action {
        val icon = Icon.createWithResource(this, ICON)
        return Notification.Action.Builder(icon, label, intent).build()
    }

    companion object {
        private const val TAG = "icebreak"
        private const val CHANNEL = "call"
        private const val NOTIFICATION = 7102
        private const val START = "dev.icebreak.call.START"
        private const val MUTE = "dev.icebreak.call.MUTE"
        private const val LEAVE = "dev.icebreak.call.LEAVE"
        private const val FLAGS = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT

        private val ICON = R.drawable.ic_stat_icebreak

        /** What `callAction` says, as `android_call.rs` reads it. */
        private const val PRESS_MUTE = 0
        private const val PRESS_LEAVE = 1
        private const val FOCUS_LOST = 2
        private const val FOCUS_GAINED = 3

        @SuppressLint("StaticFieldLeak") // The application's, which lives as long as the process.
        private lateinit var context: Context
        private val main = Handler(Looper.getMainLooper())

        // Read and written on the main thread alone.
        private var shown: Shown? = null
        private var running: CallService? = null
        private var starting = false
        private var sharing = false

        /** Kept from the activity's start, for calls told of after it has gone. */
        fun attach(application: Context) {
            context = application
        }

        /** The call is this now; the service starts with the first. */
        @JvmStatic
        fun show(
            name: String,
            status: String,
            muted: Boolean,
            connected: Boolean,
            labels: Array<String>,
        ) {
            main.post {
                val call = Shown(name, status, muted, connected, labels)
                shown = call
                val service = running
                if (service != null) {
                    service.refresh()
                } else if (!starting) {
                    start()
                }
            }
        }

        private fun start() {
            try {
                context.startForegroundService(
                    Intent(context, CallService::class.java).setAction(START),
                )
                starting = true
            } catch (error: RuntimeException) {
                // Not allowed from the background; the next change tries again.
                Log.w(TAG, "the call's service could not start", error)
            }
        }

        /** The call is over. */
        @JvmStatic
        fun end() {
            main.post {
                shown = null
                running?.finish()
            }
        }

        /**
         * Recording was allowed or refused. A call joined without it runs as
         * playback, and the system silences the microphone of such a service
         * once the app is in the background, so it takes the type anew.
         */
        fun recordingAnswered() {
            main.post { shown?.let { running?.foreground(it) } }
        }

        /**
         * The call's screen is shared from now on, or no more: Android asks a
         * service of that type. False where there's no call to share into.
         */
        fun sharing(now: Boolean): Boolean {
            if (sharing == now && !now) return true
            sharing = now
            val service = running ?: return false
            return service.foreground(shown)
        }

        /** Hears the call on the route [CallAudio] numbers `id`. */
        @JvmStatic
        fun choose(id: Int) {
            main.post { running?.audio?.choose(id) }
        }

        /** Whether the system shows this app's notifications. */
        @JvmStatic
        fun notificationsAllowed(): Boolean =
            (context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager)
                .areNotificationsEnabled()

        /** Rust's `callAction`: a button of the notification, or audio focus. */
        @JvmStatic
        private external fun callAction(code: Int)

        /** Rust's `callRoutes`: where the call can be heard, and where it is. */
        @JvmStatic
        private external fun callRoutes(
            ids: IntArray,
            kinds: IntArray,
            names: Array<String>,
            current: Int,
        )
    }
}
