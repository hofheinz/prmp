package io.github.hofheinz.prmp.data

import android.Manifest
import android.annotation.SuppressLint
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import java.io.FileNotFoundException
import java.io.InputStream

/**
 * A photo on this device, as Android's own list of them (MediaStore) has it:
 * [id] there, [path] of its folder (`DCIM/Camera/`), [added] and [modified]
 * in Unix seconds, [taken] in milliseconds (null: not known).
 */
data class PhonePhoto(
    val id: Long,
    val name: String,
    val path: String,
    val added: Long,
    val modified: Long,
    val size: Long,
    val taken: Long? = null,
)

/** A folder with photos on this device: [path] as in [PhonePhoto], [name] its last part. */
data class PhoneFolder(val path: String, val name: String, val photos: Int)

/** Which photos of this device the app may read. */
enum class PhotoAccess {
    NONE,

    /** Those the user picked, and no new ones by themselves (Android 14 and later). */
    SOME,
    ALL,
    ;

    companion object {
        fun of(ctx: Context): PhotoAccess = when {
            Build.VERSION.SDK_INT < 33 -> if (ctx.has(Manifest.permission.READ_EXTERNAL_STORAGE)) ALL else NONE
            ctx.has(Manifest.permission.READ_MEDIA_IMAGES) -> ALL
            Build.VERSION.SDK_INT >= 34 && ctx.has(Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED) -> SOME
            else -> NONE
        }

        /**
         * Whether Android gives the app photos with the place they were taken
         * at. Without it they are read all the same: this is no [PhotoAccess].
         */
        fun places(ctx: Context): Boolean = ctx.has(Manifest.permission.ACCESS_MEDIA_LOCATION)

        /** What to ask for on Android [sdk]: the one to read photos first. */
        @SuppressLint("InlinedApi") // names only, each for the versions that know it
        fun permissions(sdk: Int = Build.VERSION.SDK_INT): Array<String> = when {
            sdk < 33 -> arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
            sdk < 34 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES)
            else -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
        } + Manifest.permission.ACCESS_MEDIA_LOCATION

        private fun Context.has(p: String) = checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED
    }
}

/** The photos on this device. The app adds only what the user saves from the player ([PhotoExport]). */
object PhonePhotos {
    /** The folder for those. They came from a library, so they are not sent to one again. */
    const val SAVED = "Pictures/prmp/"

    /** Where Android tells of new ones. */
    val uri: Uri = MediaStore.Images.Media.EXTERNAL_CONTENT_URI

    /** The kinds the player reads. */
    private val KINDS = arrayOf("image/jpeg", "image/heic", "image/heif", "image/avif", "image/png", "image/webp")

    /** The address of photo [id]. */
    fun uri(id: Long): Uri = ContentUris.withAppendedId(uri, id)

    /**
     * The bytes of photo [id] as they are in its file, if Android allows that
     * ([PhotoAccess.places]), else without the place it was taken at. Blocks:
     * not on the main thread.
     */
    fun open(ctx: Context, id: Long): InputStream {
        val uri = uri(id)
        val original = if (PhotoAccess.places(ctx)) {
            try {
                ctx.contentResolver.openInputStream(MediaStore.setRequireOriginal(uri))
            } catch (_: SecurityException) {
                null
            } catch (_: UnsupportedOperationException) {
                null
            }
        } else {
            null
        }
        return original ?: ctx.contentResolver.openInputStream(uri) ?: throw FileNotFoundException("photo $id")
    }

    /**
     * All of them the app may read, but for those in [SAVED]. Blocks: not on the main thread. Throws
     * [SecurityException] without the permission.
     */
    fun list(ctx: Context): List<PhonePhoto> {
        val columns = arrayOf(
            MediaStore.Images.Media._ID,
            MediaStore.Images.Media.DISPLAY_NAME,
            MediaStore.Images.Media.RELATIVE_PATH,
            MediaStore.Images.Media.DATE_ADDED,
            MediaStore.Images.Media.DATE_MODIFIED,
            MediaStore.Images.Media.SIZE,
            MediaStore.Images.Media.DATE_TAKEN,
        )
        val which = "${MediaStore.Images.Media.MIME_TYPE} IN (${KINDS.joinToString(",") { "?" }}) AND ${MediaStore.Images.Media.SIZE} > 0"
        val out = ArrayList<PhonePhoto>()
        ctx.contentResolver.query(uri, columns, which, KINDS, null)?.use { c ->
            while (c.moveToNext()) {
                val id = c.getLong(0)
                if (c.getString(2) == SAVED) continue
                out += PhonePhoto(
                    id = id,
                    name = c.getString(1) ?: "$id.jpg",
                    path = c.getString(2).orEmpty(),
                    added = c.getLong(3),
                    modified = c.getLong(4),
                    size = c.getLong(5),
                    taken = if (c.isNull(6)) null else c.getLong(6).takeIf { it > 0 },
                )
            }
        }
        return out
    }
}

/** The folders [photos] are in, the one with most first. */
fun phoneFolders(photos: List<PhonePhoto>): List<PhoneFolder> =
    photos.groupBy { it.path }.map { (path, all) -> PhoneFolder(path, folderName(path), all.size) }
        .sortedWith(compareByDescending<PhoneFolder> { it.photos }.thenBy { it.path })

/** The last part of a folder's [path]. */
fun folderName(path: String): String = path.trimEnd('/').substringAfterLast('/')

/** Whether the camera's app puts its photos into [path]: what is uploaded unless other folders are chosen. */
fun isCameraFolder(path: String): Boolean = path.startsWith("DCIM/", ignoreCase = true) && !path.contains("screenshot", ignoreCase = true)
