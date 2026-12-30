package dev.icebreak

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.Process
import android.util.DisplayMetrics
import android.util.Log
import android.view.Display
import android.view.Surface
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * The screen shared into a call, or the one app picked in Android's dialog.
 * Android draws it onto the surface of the encoder Rust opened, and the other
 * apps' sound goes to Rust from here (`android_screen.rs`). [CallService]
 * holds it, as Android asks. Everything but the sound's thread runs on the
 * main one.
 */
object ScreenShare {
    private const val TAG = "icebreak"
    private const val ASK = 7301

    /** What `said` says, as `android_screen.rs` reads it. */
    private const val ALLOWED = 0
    private const val REFUSED = 1
    private const val FAILED = 2
    private const val SIZE = 3
    private const val ENDED = 4

    private const val RATE = 48_000
    private const val CHANNELS = 2

    /** Floats in 10 ms of the sound. */
    private const val CHUNK = RATE / 100 * CHANNELS

    @SuppressLint("StaticFieldLeak") // The application's, which lives as long as the process.
    private lateinit var context: Context
    private val main = Handler(Looper.getMainLooper())

    @Volatile
    private var shared: Shared? = null

    @Volatile
    private var hearing = false
    private var sound: Sound? = null

    /** The dialog shows, for a share that still wants its answer. */
    private var asking = false

    fun attach(application: Context) {
        context = application
    }

    /** Shows Android's dialog; Rust calls this from any thread, as the rest. */
    @JvmStatic
    fun ask() {
        main.post {
            asking = true
            val activity = IcebreakActivity.shown()
            if (activity == null) {
                said(FAILED, 0, 0)
                return@post
            }
            try {
                @Suppress("DEPRECATION")
                activity.startActivityForResult(manager().createScreenCaptureIntent(), ASK)
            } catch (error: RuntimeException) {
                Log.w(TAG, "Android's screen sharing dialog could not show", error)
                said(FAILED, 0, 0)
            }
        }
    }

    /** The dialog's answer; false for another's. */
    fun result(requestCode: Int, resultCode: Int, data: Intent?): Boolean {
        if (requestCode != ASK) return false
        // The call was left with the dialog open.
        if (!asking) return true
        asking = false
        if (resultCode != Activity.RESULT_OK || data == null) {
            said(REFUSED, 0, 0)
            return true
        }
        try {
            // Android hands the screen only to an app whose service says so.
            check(CallService.sharing(true)) { "no call to share into" }
            val next = Shared(manager().getMediaProjection(resultCode, data))
            shared?.close()
            shared = next
            val (width, height) = next.size
            said(ALLOWED, width, height)
            if (hearing) listen()
        } catch (error: RuntimeException) {
            Log.w(TAG, "the screen could not be shared", error)
            if (shared == null) CallService.sharing(false)
            said(FAILED, 0, 0)
        }
        return true
    }

    /** Draws what's shared onto [surface] from now on. */
    @JvmStatic
    fun draw(surface: Surface, width: Int, height: Int) {
        main.post { shared?.draw(surface, width, height) ?: surface.release() }
    }

    /** Draws it again though nothing in it changed. */
    @JvmStatic
    fun redraw() {
        main.post { shared?.redraw() }
    }

    @JvmStatic
    fun stop() {
        main.post {
            asking = false
            shared?.close()
            shared = null
            CallService.sharing(false)
        }
    }

    /** Starts recording the other apps, or stops; false where Android gives no sound. */
    @JvmStatic
    fun hear(wanted: Boolean): Boolean {
        hearing = wanted
        if (wanted) return listen()
        synchronized(this) {
            sound?.close()
            sound = null
        }
        return true
    }

    @Synchronized
    private fun listen(): Boolean {
        sound?.close()
        sound = null
        val from = shared ?: return false
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return false
        return try {
            sound = Sound(record(from.projection))
            true
        } catch (error: RuntimeException) {
            // Without the microphone's permission, which this needs too.
            Log.w(TAG, "the other apps could not be recorded", error)
            false
        }
    }

    /** Records what other apps play as media or in games, never a call. */
    @SuppressLint("MissingPermission", "NewApi") // Its refusal is caught, and `listen` asks the version.
    private fun record(projection: MediaProjection): AudioRecord {
        val heard = AudioPlaybackCaptureConfiguration.Builder(projection)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
            .addMatchingUsage(AudioAttributes.USAGE_GAME)
            .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
            .build()
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
            .setSampleRate(RATE)
            .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
            .build()
        val least = AudioRecord.getMinBufferSize(RATE, format.channelMask, format.encoding)
        return AudioRecord.Builder()
            .setAudioPlaybackCaptureConfig(heard)
            .setAudioFormat(format)
            .setBufferSizeInBytes(maxOf(least, CHUNK * Float.SIZE_BYTES * 4))
            .build()
    }

    private fun manager() =
        context.getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager

    /** One screen or app the person allowed, until [close]. */
    private class Shared(val projection: MediaProjection) : MediaProjection.Callback(),
        DisplayManager.DisplayListener {
        private val displays =
            context.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager
        private var display: VirtualDisplay? = null
        private var surface: Surface? = null

        /** Android says the size of what it shares, one app's too: from 14 on. */
        private var told = false
        var size = screen()
            private set

        init {
            projection.registerCallback(this, main)
            displays.registerDisplayListener(this, main)
        }

        private fun screen(): Pair<Int, Int> {
            val metrics = DisplayMetrics()
            @Suppress("DEPRECATION")
            displays.getDisplay(Display.DEFAULT_DISPLAY).getRealMetrics(metrics)
            return metrics.widthPixels to metrics.heightPixels
        }

        private fun resized(next: Pair<Int, Int>) {
            if (next == size || next.first <= 0 || next.second <= 0) return
            size = next
            said(SIZE, next.first, next.second)
        }

        override fun onCapturedContentResize(width: Int, height: Int) {
            told = true
            resized(width to height)
        }

        override fun onDisplayChanged(id: Int) {
            if (id == Display.DEFAULT_DISPLAY && !told) resized(screen())
        }

        override fun onDisplayAdded(id: Int) = Unit

        override fun onDisplayRemoved(id: Int) = Unit

        /** Stopped from the status bar, by another app's share, or as its app closed. */
        override fun onStop() {
            if (shared !== this) return
            shared = null
            close()
            CallService.sharing(false)
            said(ENDED, 0, 0)
        }

        fun draw(next: Surface, width: Int, height: Int) {
            val density = context.resources.displayMetrics.densityDpi
            val showing = display
            try {
                // Android 14 lets a consent make one display, so it's kept.
                if (showing == null) {
                    display = projection.createVirtualDisplay(
                        "Icebreak",
                        width,
                        height,
                        density,
                        DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
                        next,
                        null,
                        null,
                    )
                } else {
                    showing.surface = null
                    showing.resize(width, height, density)
                    showing.surface = next
                }
            } catch (error: RuntimeException) {
                Log.w(TAG, "the screen could not be drawn", error)
                said(FAILED, 0, 0)
            }
            surface?.release()
            surface = next
        }

        fun redraw() {
            val showing = display ?: return
            showing.surface = null
            showing.surface = surface
        }

        fun close() {
            displays.unregisterDisplayListener(this)
            projection.unregisterCallback(this)
            display?.release()
            surface?.release()
            display = null
            surface = null
            projection.stop()
        }
    }

    /** The other apps' sound, recorded until [close]. */
    private class Sound(private val record: AudioRecord) {
        @Volatile
        private var open = true
        private val thread = Thread(::run, "icebreak-screen-sound").apply {
            record.startRecording()
            start()
        }

        private fun run() {
            Process.setThreadPriority(Process.THREAD_PRIORITY_AUDIO)
            val chunk = ByteBuffer.allocateDirect(CHUNK * Float.SIZE_BYTES).order(ByteOrder.nativeOrder())
            while (open) {
                val read = record.read(chunk, chunk.capacity(), AudioRecord.READ_BLOCKING)
                if (read < 0) {
                    Log.w(TAG, "recording the other apps ended: $read")
                    break
                }
                heard(chunk, read)
            }
        }

        fun close() {
            open = false
            record.stop()
            thread.join()
            record.release()
        }
    }

    /** Rust's `said`: what became of the screen, and its size. */
    @JvmStatic
    private external fun said(what: Int, width: Int, height: Int)

    /** Rust's `heard`: [bytes] of sound in [chunk]. */
    @JvmStatic
    private external fun heard(chunk: ByteBuffer, bytes: Int)
}
