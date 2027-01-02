package dev.icebreak

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.system.Os
import android.webkit.WebView
import dev.icebreak.mobile.R
import dev.rune.RuneActivity

/**
 * Rune's activity, after handing Rust what only Java has: the folder the app
 * keeps its data in, the application's context for audio and calls, and itself
 * for the notifications' prompt. It also asks for the permissions Rust says
 * it needs, and hands the answers back.
 */
class IcebreakActivity : RuneActivity() {
    /**
     * Points a test build at the fakes in testing/ (scripts/test-android):
     * each extra named in [TEST_ENVIRONMENT] becomes that environment
     * variable, which Rust reads as on the desktop. Only a debuggable APK,
     * which `scripts/build-android --test` alone makes, takes them, and it
     * keeps those of the last launch that named any: a process that a tapped
     * notification starts has none and must reach the fakes too.
     */
    private fun applyTestEnvironment() {
        if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) return
        val kept = getSharedPreferences("test-environment", Context.MODE_PRIVATE)
        val given = TEST_ENVIRONMENT.mapNotNull { name -> intent?.getStringExtra(name)?.let { name to it } }
        if (given.isNotEmpty()) {
            val edit = kept.edit().clear()
            for ((name, value) in given) edit.putString(name, value)
            edit.commit()
        }
        for (name in TEST_ENVIRONMENT) {
            kept.getString(name, null)?.let { Os.setenv(name, it, true) }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        applyTestEnvironment()
        // The plugins' helper, which starts from the one folder Android runs
        // programs in, and where it may keep what it fetches.
        Os.setenv("ICEBREAK_PLUGINS", "${applicationInfo.nativeLibraryDir}/libicebreak_plugins.so", true)
        Os.setenv("TMPDIR", cacheDir.absolutePath, true)
        // Loads the library, which Rune would do next; its start then finds
        // the folder set.
        System.loadLibrary(nativeLibraryName())
        Share.attach(this)
        initialize(applicationContext, this, filesDir.absolutePath)
        CallService.attach(applicationContext)
        ScreenShare.attach(applicationContext)
        MessageService.attach(applicationContext)
        Conversations.attach(applicationContext)
        Connectivity.watch(applicationContext)
        current = this
        super.onCreate(savedInstanceState)
        // A tapped notification's conversation, once the window can hear it.
        opened(intent, savedInstanceState != null)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        opened(intent, false)
    }

    /** Rune keeps its Rust side running for the background connection. */
    override fun keepsHost(): Boolean = MessageService.keeping

    override fun onDestroy() {
        // Before the window goes, and the call with it. A configuration
        // change keeps both.
        if (current === this && !isChangingConfigurations) hangUp()
        PageDialog.close()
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
        if (ScreenShare.result(requestCode, resultCode, data)) return
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
    }

    private external fun initialize(context: Context, activity: Activity, files: String)

    /** Rust drops the activity it keeps for the notifications' prompt. */
    private external fun activityGone()

    private external fun hangUp()

    /** Rust reads a tapped notification's conversation from [intent]. */
    private external fun opened(intent: Intent?, recreated: Boolean)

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
            "RUNE_INSPECT_SOCKET",
            "ICEBREAK_FLUXER_TEST_SERVER",
        )

        @Volatile
        private var current: IcebreakActivity? = null

        /** The activity there is now, which a system dialog opens over. */
        fun shown(): Activity? = current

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

        /** Shows a page Icebreak serves over the window; false where the phone has no web view. */
        @JvmStatic
        fun showPage(url: String): Boolean {
            val activity = current ?: return false
            if (WebView.getCurrentWebViewPackage() == null) return false
            activity.runOnUiThread { PageDialog.show(activity, url) }
            return true
        }

        /** Closes that page; Rust calls this from any thread. */
        @JvmStatic
        fun closePage(url: String) {
            current?.runOnUiThread { PageDialog.close(url) }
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
