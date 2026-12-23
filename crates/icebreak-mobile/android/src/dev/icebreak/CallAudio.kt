package dev.icebreak

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.Looper

/**
 * The call's audio while [CallService] runs: the communication mode, audio
 * focus, and whether it's heard on the earpiece, the speaker, Bluetooth or a
 * wired headset. All on the main thread.
 *
 * [routed] runs when the routes change; [held] when another use of the audio
 * takes it for a while (a phone call ringing, an assistant), and gives it back.
 */
internal class CallAudio(
    context: Context,
    private val routed: () -> Unit,
    private val held: (Boolean) -> Unit,
) {
    class Route(val id: Int, val kind: Int, val name: String)

    private val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    private val main = Handler(Looper.getMainLooper())

    /** The route chosen before Android 12, which doesn't say its own. */
    private var chosen = 0

    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(
            AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                .build(),
        )
        .setOnAudioFocusChangeListener(
            { change ->
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> held(true)
                    AudioManager.AUDIOFOCUS_GAIN -> held(false)
                    // Another app playing for good: the call goes on with it,
                    // and comes back if it was held, as no gain follows. A
                    // duck is the system's own to do.
                    AudioManager.AUDIOFOCUS_LOSS -> held(false)
                }
            },
            main,
        )
        .build()

    private val devices = object : AudioDeviceCallback() {
        // A headset just plugged in or paired takes the call.
        override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>) {
            val headset = routes().lastOrNull { route ->
                added.any { it.isSink && kind(it) == route.kind } && route.kind >= BLUETOOTH
            }
            if (headset != null) choose(headset.id) else routed()
        }

        override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>) {
            if (routes().none { it.id == current() }) choose(preferred()) else routed()
        }
    }

    private var listener: Any? = null

    fun start() {
        audio.mode = AudioManager.MODE_IN_COMMUNICATION
        audio.requestAudioFocus(focus)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val changed = AudioManager.OnCommunicationDeviceChangedListener { routed() }
            audio.addOnCommunicationDeviceChangedListener({ main.post(it) }, changed)
            listener = changed
        }
        choose(preferred())
        audio.registerAudioDeviceCallback(devices, main)
    }

    fun stop() {
        audio.unregisterAudioDeviceCallback(devices)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            (listener as? AudioManager.OnCommunicationDeviceChangedListener)?.let {
                audio.removeOnCommunicationDeviceChangedListener(it)
            }
            audio.clearCommunicationDevice()
        } else {
            sco(false)
            @Suppress("DEPRECATION")
            audio.isSpeakerphoneOn = false
        }
        audio.abandonAudioFocusRequest(focus)
        audio.mode = AudioManager.MODE_NORMAL
    }

    fun routes(): List<Route> {
        val found = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            audio.availableCommunicationDevices
        } else {
            audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS).toList()
        }
        return found.mapNotNull { device ->
            kind(device)?.let { Route(device.id, it, device.productName.toString()) }
        }
    }

    fun current(): Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            audio.communicationDevice?.id ?: 0
        } else {
            chosen
        }

    fun choose(id: Int) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            audio.availableCommunicationDevices.firstOrNull { it.id == id }
                ?.let { audio.setCommunicationDevice(it) }
        } else {
            val route = routes().firstOrNull { it.id == id } ?: return
            chosen = id
            sco(route.kind == BLUETOOTH)
            @Suppress("DEPRECATION")
            audio.isSpeakerphoneOn = route.kind == SPEAKER
        }
        routed()
    }

    /** A headset, then Bluetooth, then the speaker, as Discord's app has a voice channel. */
    private fun preferred(): Int {
        val routes = routes()
        val order = listOf(HEADSET, BLUETOOTH, SPEAKER, EARPIECE)
        return order.firstNotNullOfOrNull { kind -> routes.firstOrNull { it.kind == kind } }?.id ?: 0
    }

    @Suppress("DEPRECATION")
    private fun sco(on: Boolean) {
        if (on) audio.startBluetoothSco() else audio.stopBluetoothSco()
        audio.isBluetoothScoOn = on
    }

    private fun kind(device: AudioDeviceInfo): Int? = when (device.type) {
        AudioDeviceInfo.TYPE_BUILTIN_EARPIECE -> EARPIECE
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> SPEAKER
        AudioDeviceInfo.TYPE_BLUETOOTH_SCO, TYPE_BLE_HEADSET -> BLUETOOTH
        AudioDeviceInfo.TYPE_WIRED_HEADSET,
        AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
        AudioDeviceInfo.TYPE_USB_HEADSET,
        -> HEADSET
        else -> null
    }

    companion object {
        /** A route's kind, as `android_call.rs` reads it. */
        const val EARPIECE = 0
        const val SPEAKER = 1
        const val BLUETOOTH = 2
        const val HEADSET = 3

        /** `AudioDeviceInfo.TYPE_BLE_HEADSET`, of Android 12. */
        private const val TYPE_BLE_HEADSET = 26
    }
}
