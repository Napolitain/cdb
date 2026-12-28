package io.github.napolitain.cdb

import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import java.io.File
import java.io.IOException

/** Moves photos from the app's own directory to the phone's gallery. */
object Gallery {
    private const val DIRECTORY = "DCIM/cdb"
    private val sony = mapOf("arw" to "image/x-sony-arw", "hif" to "image/heif")

    /**
     * Copies [file] to the gallery and deletes it only when the copy is complete. If this
     * fails, the file stays, and [addAll] tries again later.
     */
    fun add(context: Context, file: File) {
        val extension = file.extension.lowercase()
        val type = sony[extension] ?: MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension)
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
            put(MediaStore.MediaColumns.MIME_TYPE, type ?: "application/octet-stream")
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val volume = MediaStore.VOLUME_EXTERNAL_PRIMARY
        val collection = if (type?.startsWith("image/") == true) {
            values.put(MediaStore.MediaColumns.RELATIVE_PATH, DIRECTORY)
            MediaStore.Images.Media.getContentUri(volume)
        } else {
            values.put(MediaStore.MediaColumns.RELATIVE_PATH, "Download/cdb")
            MediaStore.Downloads.getContentUri(volume)
        }
        val resolver = context.contentResolver
        val target = try {
            resolver.insert(collection, values)
        } catch (problem: IllegalArgumentException) {
            throw IOException("the gallery refused ${file.name}", problem)
        } ?: throw IOException("no place in the gallery")
        try {
            copy(context, file, target)
            val done = ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }
            if (resolver.update(target, done, null, null) != 1) throw IOException("the gallery refused ${file.name}")
        } catch (problem: IOException) {
            resolver.delete(target, null, null)
            throw problem
        }
        file.delete()
    }

    private fun copy(context: Context, file: File, target: Uri) {
        val output = context.contentResolver.openFileDescriptor(target, "w") ?: throw IOException("cannot write to the gallery")
        output.use { descriptor ->
            java.io.FileOutputStream(descriptor.fileDescriptor).use { stream ->
                val copied = file.inputStream().use { it.copyTo(stream, 1 shl 20) }
                stream.fd.sync()
                if (copied != file.length()) throw IOException("${file.name} was not copied completely")
            }
        }
    }

    /** Adds the photos that an earlier run could not. Returns what went wrong, if anything. */
    fun addAll(context: Context, directory: File): String? {
        val problems = directory.listFiles().orEmpty().filter { it.isFile }.mapNotNull {
            try {
                add(context, it)
                null
            } catch (problem: IOException) {
                problem.message
            }
        }
        return problems.firstOrNull()
    }
}
