package io.github.napolitain.cdb

import android.content.ContentUris
import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.provider.MediaStore
import android.util.Size
import android.webkit.MimeTypeMap
import java.io.File
import java.io.IOException

/** A photo in the phone's gallery. */
data class Photo(val name: String, val bytes: Long, val uri: Uri)

/** Moves photos from the app's own directory to the phone's gallery. */
object Gallery {
    private val DIRECTORY = if (BuildConfig.SIMULATED) "DCIM/cdb simulated" else "DCIM/cdb"
    private val sony = mapOf("arw" to "image/x-sony-arw", "hif" to "image/heif")

    /**
     * Copies [file] to the gallery and deletes it only when the copy is complete. If this
     * fails, the file stays, and [addAll] tries again later.
     */
    fun add(context: Context, file: File): Photo {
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
        val photo = Photo(file.name, file.length(), target)
        file.delete()
        return photo
    }

    /** The newest photos this app put in the gallery, newest first. */
    fun newest(context: Context, count: Int): List<Photo> {
        val columns = arrayOf(MediaStore.MediaColumns._ID, MediaStore.MediaColumns.DISPLAY_NAME, MediaStore.MediaColumns.SIZE)
        val where = "${MediaStore.MediaColumns.RELATIVE_PATH} = ?"
        val images = MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY)
        val order = "${MediaStore.MediaColumns._ID} DESC"
        val rows = context.contentResolver.query(images, columns, where, arrayOf("$DIRECTORY/"), order) ?: return emptyList()
        return rows.use {
            generateSequence { if (it.moveToNext()) it else null }.take(count).map { row ->
                Photo(row.getString(1).orEmpty(), row.getLong(2), ContentUris.withAppendedId(images, row.getLong(0)))
            }.toList()
        }
    }

    /** A picture of the photo at most this large, or null if the phone cannot read the format. */
    fun picture(context: Context, photo: Photo, width: Int, height: Int): Bitmap? = try {
        context.contentResolver.loadThumbnail(photo.uri, Size(width, height), null)
    } catch (_: IOException) {
        null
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
