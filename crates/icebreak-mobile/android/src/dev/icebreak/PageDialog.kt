package dev.icebreak

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Dialog
import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.LinearLayout
import android.widget.TextView

/**
 * A page Icebreak serves itself, a captcha, over the window. The phone's
 * browser would put Icebreak in the background, where Android freezes a
 * process that keeps no service, and nothing would answer the page: a dialog
 * leaves the activity in front.
 *
 * Every method runs on the main thread.
 */
class PageDialog private constructor(private val activity: Activity, private val url: String) :
    Dialog(activity, android.R.style.Theme_DeviceDefault_NoActionBar) {
    private val page = WebView(activity)

    @SuppressLint("SetJavaScriptEnabled")
    private fun open() {
        page.settings.javaScriptEnabled = true
        page.settings.domStorageEnabled = true
        page.settings.allowFileAccess = false
        page.settings.allowContentAccess = false
        // The challenge's frames are another site's than the page's.
        CookieManager.getInstance().setAcceptThirdPartyCookies(page, true)
        page.setBackgroundColor(BACKGROUND)
        page.webViewClient = Client()

        val density = activity.resources.displayMetrics.density
        val close = TextView(activity).apply {
            // In the system's language, as Android translates it.
            setText(android.R.string.cancel)
            setTextColor(Color.WHITE)
            textSize = 16f
            gravity = Gravity.CENTER
            minWidth = (48 * density).toInt()
            minHeight = (48 * density).toInt()
            setPadding((16 * density).toInt(), 0, (16 * density).toInt(), 0)
            isFocusable = true
            setOnClickListener { cancel() }
        }
        val layout = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(BACKGROUND)
            addView(close, LinearLayout.LayoutParams(WRAP, WRAP))
            addView(page, LinearLayout.LayoutParams(MATCH, 0, 1f))
            setOnApplyWindowInsetsListener { view, insets -> clear(view, insets) }
        }
        setContentView(layout, ViewGroup.LayoutParams(MATCH, MATCH))
        window?.setLayout(MATCH, MATCH)
        setOnDismissListener {
            if (shown === this) shown = null
            layout.removeView(page)
            page.destroy()
        }
        page.loadUrl(url)
        show()
    }

    /** Keeps the page out from under the bars, the camera and the keyboard. */
    private fun clear(view: View, insets: WindowInsets): WindowInsets {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val taken = insets.getInsets(
                WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout() or
                    WindowInsets.Type.ime(),
            )
            view.setPadding(taken.left, taken.top, taken.right, taken.bottom)
            return WindowInsets.CONSUMED
        }
        @Suppress("DEPRECATION")
        view.setPadding(
            insets.systemWindowInsetLeft,
            insets.systemWindowInsetTop,
            insets.systemWindowInsetRight,
            insets.systemWindowInsetBottom,
        )
        @Suppress("DEPRECATION")
        return insets.consumeSystemWindowInsets()
    }

    private inner class Client : WebViewClient() {
        /** A link out of the page, such as the captcha's privacy policy, is the browser's. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (!request.isForMainFrame || request.url == Uri.parse(url)) return false
            if (request.url.scheme == "https") {
                try {
                    activity.startActivity(Intent(Intent.ACTION_VIEW, request.url))
                } catch (_: ActivityNotFoundException) {
                    // No browser: the page stays.
                }
            }
            return true
        }

        /** Android ended the page's process: the sign-in can open it again. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            dismiss()
            return true
        }
    }

    companion object {
        private const val MATCH = ViewGroup.LayoutParams.MATCH_PARENT
        private const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT

        /** The page's own background, `captcha/mod.rs`. */
        private const val BACKGROUND = 0xFF1E1F22.toInt()

        private var shown: PageDialog? = null

        fun show(activity: Activity, url: String) {
            if (activity.isFinishing || activity.isDestroyed) return
            shown?.dismiss()
            shown = PageDialog(activity, url).also { it.open() }
        }

        /** Closes the page at [url], or whichever shows when none is named. */
        fun close(url: String? = null) {
            shown?.let { if (url == null || it.url == url) it.dismiss() }
        }
    }
}
