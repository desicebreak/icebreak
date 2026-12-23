package dev.icebreak

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Parcelable
import android.os.ext.SdkExtensions
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.system.Os
import android.util.Log
import android.webkit.MimeTypeMap
import java.io.File
import java.io.IOException
import java.lang.ref.WeakReference
import java.util.UUID

/**
 * Sharing and pictures, which Rune has no Android side for: the system's share
 * sheet, its photo picker and its camera app, and the screening of what other
 * apps share in, which Rune then reads (`dispatchShareIntent`). Rust calls
 * the `@JvmStatic` ones from any thread (src/share.rs).
 */
object Share {
    private const val TAG = "IcebreakShare"
    private const val PICK = 7201
    private const val CAPTURE = 7202
    private const val CAMERA = 7203

    /** The most pictures picked at once, Discord's most attachments. */
    private const val MOST = 10

    /** The most bytes picked at once, the largest upload Discord takes. */
    private const val MOST_BYTES = 500L * 1024 * 1024

    /** The most shared files looked at; Rust takes [MOST] and says it left some. */
    private const val MOST_SHARED = 64

    private var activity = WeakReference<Activity>(null)
    private var cleaned = false

    /** The file the camera app is writing. */
    private var capture: File? = null

    fun attach(current: Activity) {
        activity = WeakReference(current)
        // Rust's temporary folder, which Android before 13 leaves unset.
        Os.setenv("TMPDIR", current.cacheDir.absolutePath, true)
        if (!cleaned) {
            cleaned = true
            clean(current.cacheDir)
        }
    }

    fun detach(gone: Activity) {
        if (activity.get() === gone) activity.clear()
    }

    /**
     * What an earlier run of the process left in the cache: copies of files
     * that waited in a composer, and pictures. What was shared out is kept a
     * day, as the app it went to may still read it.
     */
    private fun clean(cache: File) {
        val day = System.currentTimeMillis() - 24 * 60 * 60 * 1000
        cache.listFiles()?.forEach { folder ->
            if (folder.name.startsWith("icebreak-staged-") || folder.name == ShareProvider.PHOTOS) {
                folder.deleteRecursively()
            }
        }
        File(cache, ShareProvider.OUT).listFiles()?.forEach { shared ->
            if (shared.lastModified() < day) shared.deleteRecursively()
        }
    }

    /** Shows the share sheet with [text] or the files at [paths], which are moved where it can read them. */
    @JvmStatic
    fun send(text: String?, paths: Array<String>) = onActivity { current ->
        val uris = ArrayList(paths.mapNotNull { offer(current, File(it)) })
        if (uris.isEmpty() && text == null) return@onActivity
        val intent = Intent(if (uris.size > 1) Intent.ACTION_SEND_MULTIPLE else Intent.ACTION_SEND)
        if (uris.isEmpty()) {
            intent.type = "text/plain"
        } else {
            intent.type = uris.map { ShareProvider.typeOf(it.lastPathSegment) }.distinct().singleOrNull() ?: "*/*"
            if (uris.size > 1) {
                intent.putParcelableArrayListExtra(Intent.EXTRA_STREAM, uris)
            } else {
                intent.putExtra(Intent.EXTRA_STREAM, uris[0])
            }
            // The sheet's preview and the grant go by the clip.
            val clip = ClipData.newRawUri(null, uris[0])
            uris.drop(1).forEach { clip.addItem(ClipData.Item(it)) }
            intent.clipData = clip
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        if (text != null) intent.putExtra(Intent.EXTRA_TEXT, text)
        val chooser = Intent.createChooser(intent, null)
        // Within Icebreak there's Forward; its own files would be turned away.
        chooser.putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, arrayOf(current.componentName))
        try {
            current.startActivity(chooser)
        } catch (error: RuntimeException) {
            Log.w(TAG, "could not show the share sheet", error)
        }
    }

    /** Moves [file], which must be the app's own cache's, where [ShareProvider] serves it. */
    private fun offer(context: Context, file: File): Uri? {
        val cache = context.cacheDir.canonicalPath + File.separator
        if (!file.canonicalPath.startsWith(cache) || !file.isFile) return null
        val token = token()
        val target = File(context.cacheDir, "${ShareProvider.OUT}/$token/${file.name}")
        if (target.parentFile?.mkdirs() != true || !file.renameTo(target)) return null
        return ShareProvider.uri(context, ShareProvider.OUT, token, target.name)
    }

    /** Whether [uri] is another app's content, never a file path or one of Icebreak's own providers. */
    private fun foreign(context: Context, uri: Uri): Boolean {
        if (!"content".equals(uri.scheme, ignoreCase = true)) return false
        // `content://user@authority` names the same provider.
        val authority = uri.authority?.substringAfterLast('@') ?: return false
        val own = context.packageName
        if (authority.isEmpty() || authority == own || authority.startsWith("$own.")) return false
        @Suppress("DEPRECATION")
        val provider = context.packageManager.resolveContentProvider(authority, 0)
        return provider == null || provider.packageName != own
    }

    /**
     * [intent] as Rune may read it: a share holds only text and the streams
     * [foreign] lets through, so no other app can have Icebreak read its own
     * private files back to it. A share that can't be read at all is dropped.
     */
    fun screen(context: Context, intent: Intent?): Intent? {
        if (intent == null) return null
        val action = intent.action
        if (action != Intent.ACTION_SEND && action != Intent.ACTION_SEND_MULTIPLE) return intent
        return try {
            val streams = LinkedHashSet<Uri>()
            if (action == Intent.ACTION_SEND) {
                @Suppress("DEPRECATION")
                (intent.getParcelableExtra<Parcelable>(Intent.EXTRA_STREAM) as? Uri)?.let { streams.add(it) }
            } else {
                @Suppress("DEPRECATION")
                intent.getParcelableArrayListExtra<Parcelable>(Intent.EXTRA_STREAM)
                    ?.forEach { if (it is Uri) streams.add(it) }
            }
            intent.clipData?.let { clip ->
                for (at in 0 until minOf(clip.itemCount, MOST_SHARED)) clip.getItemAt(at).uri?.let { streams.add(it) }
            }
            val kept = ArrayList(streams.asSequence().take(MOST_SHARED).filter { foreign(context, it) }.toList())
            val clean = Intent(if (kept.size > 1) Intent.ACTION_SEND_MULTIPLE else Intent.ACTION_SEND)
            clean.addFlags(intent.flags)
            clean.type = intent.type
            val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)
                ?: intent.getCharSequenceArrayListExtra(Intent.EXTRA_TEXT)?.filterNotNull()?.joinToString("\n")
            text?.let { clean.putExtra(Intent.EXTRA_TEXT, it) }
            intent.getCharSequenceExtra(Intent.EXTRA_SUBJECT)?.let { clean.putExtra(Intent.EXTRA_SUBJECT, it) }
            if (kept.size > 1) {
                clean.putParcelableArrayListExtra(Intent.EXTRA_STREAM, kept)
            } else {
                kept.firstOrNull()?.let { clean.putExtra(Intent.EXTRA_STREAM, it) }
            }
            clean
        } catch (error: RuntimeException) {
            Log.w(TAG, "could not read what was shared", error)
            null
        }
    }

    private fun photoPicker(): Boolean = Build.VERSION.SDK_INT >= 33 ||
        Build.VERSION.SDK_INT >= 30 && SdkExtensions.getExtensionVersion(Build.VERSION_CODES.R) >= 2

    /** Shows the system's photo picker, which needs no permission. */
    @JvmStatic
    fun pickPhotos() = onActivity { current ->
        val intent = if (photoPicker()) {
            Intent(MediaStore.ACTION_PICK_IMAGES).putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, MOST)
        } else {
            Intent(Intent.ACTION_GET_CONTENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*")
                .putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("image/*", "video/*"))
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        launch(current, intent, PICK)
    }

    /**
     * Opens the system's camera app for one photo. It needs no permission of
     * Icebreak's, unless the manifest declares the camera's, which Android
     * then wants granted first.
     */
    @JvmStatic
    fun takePhoto() = onActivity { current ->
        @Suppress("DEPRECATION")
        val declared = current.packageManager
            .getPackageInfo(current.packageName, PackageManager.GET_PERMISSIONS)
            .requestedPermissions?.contains(Manifest.permission.CAMERA) == true
        if (declared && current.checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            current.requestPermissions(arrayOf(Manifest.permission.CAMERA), CAMERA)
            return@onActivity
        }
        val token = token()
        val file = File(current.cacheDir, "${ShareProvider.PHOTOS}/$token/photo-${System.currentTimeMillis()}.jpg")
        if (file.parentFile?.mkdirs() != true) {
            picked(null)
            return@onActivity
        }
        capture = file
        val uri = ShareProvider.uri(current, ShareProvider.PHOTOS, token, file.name)
        val intent = Intent(MediaStore.ACTION_IMAGE_CAPTURE)
            .putExtra(MediaStore.EXTRA_OUTPUT, uri)
            .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        intent.clipData = ClipData.newRawUri(null, uri)
        launch(current, intent, CAPTURE)
    }

    /** True when the answered permission was the camera's, asked by [takePhoto]. */
    fun permissionResult(code: Int, results: IntArray): Boolean {
        if (code != CAMERA) return false
        if (results.firstOrNull() == PackageManager.PERMISSION_GRANTED) takePhoto() else picked(null)
        return true
    }

    /** True when the answered activity was the picker or the camera. */
    fun result(context: Context, code: Int, result: Int, data: Intent?): Boolean {
        if (code == CAPTURE) {
            val file = capture
            capture = null
            val taken = result == Activity.RESULT_OK && file != null && file.length() > 0
            if (!taken) file?.delete()
            // With the process gone meanwhile, the file's name is too.
            picked(if (taken) arrayOf(file.absolutePath) else emptyArray())
            return true
        }
        if (code != PICK) return false
        val uris = ArrayList<Uri>()
        if (result == Activity.RESULT_OK && data != null) {
            data.clipData?.let { clip -> for (at in 0 until clip.itemCount) clip.getItemAt(at).uri?.let { uris.add(it) } }
            if (uris.isEmpty()) data.data?.let { uris.add(it) }
        }
        val app = context.applicationContext
        // Copied off the main thread: a video takes a while.
        Thread {
            var left = MOST_BYTES
            val paths = uris.take(MOST).mapNotNull { uri ->
                copy(app, uri, left)?.also { left -= it.length() }?.absolutePath
            }
            picked(if (paths.isEmpty() && uris.isNotEmpty()) null else paths.toTypedArray())
        }.start()
        return true
    }

    /** A copy of the picked [uri] of at most [most] bytes; none if it can't be had. */
    private fun copy(context: Context, uri: Uri, most: Long): File? {
        if (!foreign(context, uri)) return null
        val target = File(context.cacheDir, "${ShareProvider.PHOTOS}/${token()}/${nameOf(context, uri)}")
        return try {
            if (target.parentFile?.mkdirs() != true) return null
            val whole = context.contentResolver.openInputStream(uri)?.use { input ->
                target.outputStream().use { output ->
                    val buffer = ByteArray(1 shl 16)
                    var copied = 0L
                    while (copied <= most) {
                        val read = input.read(buffer)
                        if (read < 0) break
                        output.write(buffer, 0, read)
                        copied += read
                    }
                    copied <= most
                }
            }
            if (whole == true) target else null.also { target.delete() }
        } catch (error: IOException) {
            Log.w(TAG, "could not copy a picked file", error)
            null.also { target.delete() }
        } catch (error: RuntimeException) {
            Log.w(TAG, "could not copy a picked file", error)
            null.also { target.delete() }
        }
    }

    /** The picked file's own name, with no path in it. */
    private fun nameOf(context: Context, uri: Uri): String {
        val given = try {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                if (it.moveToFirst()) it.getString(0) else null
            }
        } catch (_: RuntimeException) {
            null
        }
        val name = given.orEmpty().substringAfterLast('/').substringAfterLast('\\')
            .filter { !it.isISOControl() }.takeLast(100)
        if (name.isNotEmpty() && name != "." && name != "..") return name
        val extension = MimeTypeMap.getSingleton().getExtensionFromMimeType(context.contentResolver.getType(uri))
        return "picture.${extension ?: "jpg"}"
    }

    private fun token(): String = UUID.randomUUID().toString().replace("-", "")

    private fun launch(current: Activity, intent: Intent, code: Int) {
        try {
            current.startActivityForResult(intent, code)
        } catch (error: ActivityNotFoundException) {
            Log.w(TAG, "no app answers", error)
            picked(null)
        } catch (error: SecurityException) {
            Log.w(TAG, "not allowed", error)
            picked(null)
        }
    }

    private fun onActivity(run: (Activity) -> Unit) {
        val current = activity.get() ?: return
        current.runOnUiThread { run(current) }
    }

    /** Rust's `picked`: the files chosen, none chosen as an empty array, and null when they couldn't be got. */
    @JvmStatic
    private external fun picked(paths: Array<String>?)
}
