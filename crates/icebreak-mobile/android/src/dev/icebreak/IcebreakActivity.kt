package dev.icebreak

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.os.Bundle
import android.system.Os
import dev.icebreak.mobile.R
import dev.rune.RuneActivity

/**
 * Rune's activity, after handing Rust what only Java has: the folder the app
 * keeps its data in, the application's context for audio and calls, and itself
 * for the notifications' prompt. It also asks for the permissions Rust says
 * it needs, and hands the answers back.
 */
class IcebreakActivity : RuneActivity() {
    private val connectivity by lazy { getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager }
    private val cost = object : ConnectivityManager.NetworkCallback() {
        override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
            networkCost(!caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED))
        }

        override fun onLost(network: Network) = networkCost(true)
    }

    private external fun networkCost(restricted: Boolean)

    /**
     * Points a test build at the fakes in testing/ (scripts/test-android):
     * each extra named in [TEST_ENVIRONMENT] becomes that environment
     * variable, which Rust reads as on the desktop. Only a debuggable APK,
     * which `scripts/build-android --test` alone makes, takes them.
     */
    private fun applyTestEnvironment() {
        if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) return
        for (name in TEST_ENVIRONMENT) {
            intent?.getStringExtra(name)?.let { Os.setenv(name, it, true) }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        applyTestEnvironment()
        // Loads the library, which Rune would do next; its start then finds
        // the folder set.
        System.loadLibrary(nativeLibraryName())
        Share.attach(this)
        initialize(applicationContext, this, filesDir.absolutePath)
        CallService.attach(applicationContext)
        networkCost(connectivity.isActiveNetworkMetered)
        connectivity.registerDefaultNetworkCallback(cost)
        current = this
        super.onCreate(savedInstanceState)
    }

    override fun onDestroy() {
        connectivity.unregisterNetworkCallback(cost)
        // Before the window goes, and the call with it. A configuration
        // change keeps both.
        if (current === this && !isChangingConfigurations) hangUp()
        activityGone()
        Share.detach(this)
        if (current === this) current = null
        super.onDestroy()
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (Share.permissionResult(requestCode, grantResults)) return
        if (requestCode == MICROPHONE) CallService.recordingAnswered()
        permissionResult(requestCode, arrayOf(*permissions), grantResults)
    }

    /** Rune reads what another app shared once it's screened. */
    override fun dispatchShareIntent(intent: Intent?): Boolean =
        super.dispatchShareIntent(Share.screen(this, intent))

    @Deprecated("The activity has no AndroidX result contracts.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (Share.result(this, requestCode, resultCode, data)) return
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
    }

    private external fun initialize(context: Context, activity: Activity, files: String)

    /** Rust drops the activity it keeps for the notifications' prompt. */
    private external fun activityGone()

    private external fun hangUp()

    /** Rust's `permissionResult`: the answer to a prompt, by its request code. */
    private external fun permissionResult(
        code: Int,
        permissions: Array<String>,
        results: IntArray,
    )

    companion object {
        /** The request code of the microphone's prompt; the notifications' is Rune's. */
        const val MICROPHONE = 7101

        private val TEST_ENVIRONMENT = arrayOf(
            "ICEBREAK_DISCORD_TEST_SERVER",
            "ICEBREAK_DISCORD_TEST_UNLINKED",
            "ICEBREAK_ANDROID_SOFTWARE_VIDEO",
            "ICEBREAK_FLUXER_TEST_SERVER",
        )

        @Volatile
        private var current: IcebreakActivity? = null

        /** Whether recording is allowed; Rust calls this from any thread. */
        @JvmStatic
        fun microphoneGranted(): Boolean {
            val activity = current ?: return false
            return activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) ==
                PackageManager.PERMISSION_GRANTED
        }

        /** The package that installed this copy, which may update it; empty if none says. */
        @JvmStatic
        fun installer(): String {
            val activity = current ?: return ""
            val packages = activity.packageManager
            val name = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                packages.getInstallSourceInfo(activity.packageName).installingPackageName
            } else {
                @Suppress("DEPRECATION")
                packages.getInstallerPackageName(activity.packageName)
            }
            return name ?: ""
        }

        /** The status bar's icon, for Rune's notifications, which would show the launcher's. */
        @JvmStatic
        fun statusIcon(): Int = R.drawable.ic_stat_icebreak

        /** Shows the system's prompt; the answer reaches `onRequestPermissionsResult`. */
        @JvmStatic
        fun askMicrophone() {
            val activity = current ?: return
            activity.runOnUiThread {
                activity.requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), MICROPHONE)
            }
        }
    }
}
