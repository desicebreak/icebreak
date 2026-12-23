package dev.icebreak

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.File
import java.io.FileNotFoundException

/**
 * Hands other apps the files Icebreak shares, and the camera app the one it
 * writes: `content://<package>.share/<out|photos>/<token>/<name>`, under the
 * cache's folders of those names and nothing else. It is not exported, so an
 * app reaches only a URI Android granted it for a while. AndroidX's
 * FileProvider would do this, but `rune android build` compiles against no
 * library.
 */
class ShareProvider : ContentProvider() {
    override fun onCreate(): Boolean = true

    /** The file [uri] names, if it is one of the two folders'. */
    private fun fileOf(uri: Uri): File? {
        val cache = context?.cacheDir ?: return null
        val parts = uri.pathSegments
        if (parts.size != 3 || parts[0] != OUT && parts[0] != PHOTOS) return null
        val root = File(cache, parts[0]).canonicalFile
        val file = File(File(root, parts[1]), parts[2]).canonicalFile
        // `..` or a link must not lead out of the folder.
        return file.takeIf { it.path.startsWith(root.path + File.separator) }
    }

    override fun getType(uri: Uri): String? = fileOf(uri)?.let { typeOf(it.name) }

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor? {
        val file = fileOf(uri) ?: return null
        val columns: Array<out String> =
            projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        val cursor = MatrixCursor(columns, 1)
        cursor.addRow(
            columns.map {
                when (it) {
                    OpenableColumns.DISPLAY_NAME -> file.name
                    OpenableColumns.SIZE -> file.length()
                    else -> null
                }
            },
        )
        return cursor
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        val file = fileOf(uri) ?: throw FileNotFoundException("no such shared file")
        // Only a photo being taken is written.
        if (mode != "r" && uri.pathSegments[0] != PHOTOS) throw SecurityException("read only")
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.parseMode(mode))
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = throw UnsupportedOperationException()

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int =
        throw UnsupportedOperationException()

    override fun update(
        uri: Uri,
        values: ContentValues?,
        selection: String?,
        selectionArgs: Array<out String>?,
    ): Int = throw UnsupportedOperationException()

    companion object {
        const val OUT = "out"
        const val PHOTOS = "photos"

        fun uri(context: Context, folder: String, token: String, name: String): Uri = Uri.Builder()
            .scheme("content")
            .authority("${context.packageName}.share")
            .appendPath(folder)
            .appendPath(token)
            .appendPath(name)
            .build()

        fun typeOf(name: String?): String {
            val extension = name.orEmpty().substringAfterLast('.', "").lowercase()
            return MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension) ?: "application/octet-stream"
        }
    }
}
