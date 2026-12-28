package io.github.hofheinz.prmp.ui.photos

import io.github.hofheinz.prmp.api.Photo
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * What is shown of a photo once it is turned: its edges as fractions of the
 * turned photo's width and height, from 0 (left, top) to 1.
 */
internal data class Crop(val left: Float, val top: Float, val right: Float, val bottom: Float) {
    val width: Float get() = right - left
    val height: Float get() = bottom - top

    /** All of the photo, give or take what nobody sees. */
    val whole: Boolean get() = left < NOTHING && top < NOTHING && right > 1 - NOTHING && bottom > 1 - NOTHING

    /** The same part of the photo turned by 90° clockwise ([right]), or the other way. */
    fun turned(right: Boolean): Crop =
        if (right) Crop(1 - bottom, left, 1 - top, this.right) else Crop(top, 1 - this.right, bottom, 1 - left)

    /**
     * This frame in another shape, [ratio] wide for each 1 high (in
     * fractions, see [ratioOf]): as wide as it is if that fits, around the
     * same middle as far as the photo reaches.
     */
    fun shaped(ratio: Float): Crop {
        var w = width
        var h = w / ratio
        if (h > 1) {
            h = 1f
            w = ratio
        }
        return at((left + right - w) / 2, (top + bottom - h) / 2, w, h)
    }

    /**
     * The frame after its [grip] was dragged by [dx] and [dy] (fractions of
     * the photo), kept in the shape [ratio] unless that is null. It stays
     * within the photo and does not get smaller than the player allows.
     */
    fun dragged(grip: CropGrip, dx: Float, dy: Float, ratio: Float?): Crop = when {
        grip == CropGrip.MOVE -> at(left + dx, top + dy, width, height)
        ratio == null -> Crop(
            if (grip.x < 0) (left + dx).coerceIn(0f, max(0f, right - LEAST)) else left,
            if (grip.y < 0) (top + dy).coerceIn(0f, max(0f, bottom - LEAST)) else top,
            if (grip.x > 0) (right + dx).coerceIn(min(left + LEAST, 1f), 1f) else right,
            if (grip.y > 0) (bottom + dy).coerceIn(min(top + LEAST, 1f), 1f) else bottom,
        )
        else -> shapedDrag(grip, dx, dy, ratio)
    }

    private fun shapedDrag(grip: CropGrip, dx: Float, dy: Float, ratio: Float): Crop {
        // As wide as the drag wants it by either direction, and as there is room for.
        val byX = if (grip.x == 0) 0f else width + grip.x * dx
        val byY = if (grip.y == 0) 0f else (height + grip.y * dy) * ratio
        val roomX = if (grip.x > 0) 1 - left else if (grip.x < 0) right else 1f
        val roomY = if (grip.y > 0) 1 - top else if (grip.y < 0) bottom else 1f
        val most = min(roomX, roomY * ratio)
        val w = max(byX, byY).coerceIn(min(LEAST * max(1f, ratio), most), most)
        val h = w / ratio
        // The corner or edge across from the grip stays; an edge alone keeps the middle.
        val x = if (grip.x > 0) left else if (grip.x < 0) right - w else (left + right - w) / 2
        val y = if (grip.y > 0) top else if (grip.y < 0) bottom - h else (top + bottom - h) / 2
        return at(x, y, w, h)
    }

    /** For the player: left, top, right, bottom. */
    fun toList(): List<Float> = (if (whole) WHOLE else this).run { listOf(left, top, right, bottom).map { (it * 100_000).roundToInt() / 100_000f } }

    companion object {
        /** The least width and height of a frame. */
        const val LEAST = 0.05f
        private const val NOTHING = 0.001f

        val WHOLE = Crop(0f, 0f, 1f, 1f)

        /** The player's four numbers; all of the photo if they are none. */
        fun of(list: List<Float>?): Crop = if (list?.size == 4) Crop(list[0], list[1], list[2], list[3]) else WHOLE

        /** A frame of [w] × [h] at [x], [y], moved as little as needed to be on the photo. */
        private fun at(x: Float, y: Float, w: Float, h: Float): Crop {
            val l = x.coerceIn(0f, (1 - w).coerceAtLeast(0f))
            val t = y.coerceIn(0f, (1 - h).coerceAtLeast(0f))
            return Crop(l, t, min(l + w, 1f), min(t + h, 1f))
        }
    }
}

/** What of a crop frame is dragged: all of it, an edge or a corner; [x] and [y]: on which side it is. */
internal enum class CropGrip(val x: Int, val y: Int) {
    MOVE(0, 0),
    LEFT(-1, 0),
    RIGHT(1, 0),
    TOP(0, -1),
    BOTTOM(0, 1),
    TOP_LEFT(-1, -1),
    TOP_RIGHT(1, -1),
    BOTTOM_LEFT(-1, 1),
    BOTTOM_RIGHT(1, 1),
    ;

    companion object {
        /**
         * The grip of [c] at [x], [y]: an edge within [reachX] or [reachY] of
         * it, a corner where two meet; all in fractions of the photo. Null
         * outside the frame.
         */
        fun at(c: Crop, x: Float, y: Float, reachX: Float, reachY: Float): CropGrip? {
            if (x < c.left - reachX || x > c.right + reachX || y < c.top - reachY || y > c.bottom + reachY) return null
            // In a small frame, both edges are near: the nearer one, and the middle third moves it.
            fun side(at: Float, low: Float, high: Float, reach: Float): Int {
                val within = min(reach, (high - low) / 3)
                val toLow = at - low
                val toHigh = high - at
                return when {
                    toLow < within && toLow <= toHigh -> -1
                    toHigh < within -> 1
                    else -> 0
                }
            }
            val sx = side(x, c.left, c.right, reachX)
            val sy = side(y, c.top, c.bottom, reachY)
            return entries.first { it.x == sx && it.y == sy }
        }
    }
}

/** The shapes a photo can be cropped to. */
internal enum class CropShape { FREE, WIDE, ORIGINAL }

/** How a photo is shown in an album, while it is edited: turned by [rotate] degrees clockwise, then cropped. */
internal data class PhotoEdit(val rotate: Int = 0, val crop: Crop = Crop.WHOLE, val caption: String = "", val shape: CropShape = CropShape.FREE) {
    /** The shape of the frame for a photo [aspect] wide for each 1 high as it is in the library; null: any. */
    fun ratio(aspect: Float): Float? = when (shape) {
        CropShape.FREE -> null
        CropShape.WIDE -> (16f / 9f) / turnedAspect(aspect)
        CropShape.ORIGINAL -> 1f
    }

    /** How wide the turned photo is for each 1 high. */
    fun turnedAspect(aspect: Float): Float = if (rotate % 180 == 0) aspect else 1 / aspect

    /** Turned by another 90°; the frame stays on the same part of the photo, or keeps its shape for the TV. */
    fun turned(right: Boolean, aspect: Float): PhotoEdit = copy(rotate = Math.floorMod(rotate + (if (right) 90 else -90), 360), crop = crop.turned(right)).kept(aspect)

    fun shaped(shape: CropShape, aspect: Float): PhotoEdit = copy(shape = shape).kept(aspect)

    private fun kept(aspect: Float): PhotoEdit = ratio(aspect)?.let { r ->
        // Turned, a frame of the photo's own shape is one already.
        if (abs(crop.width / crop.height / r - 1) < 0.01f) this else copy(crop = crop.shaped(r))
    } ?: this

    /** Whether the photo would be shown otherwise than as [other]. */
    fun differs(other: PhotoEdit): Boolean = rotate != other.rotate || crop.toList() != other.crop.toList() || caption.trim() != other.caption.trim()

    companion object {
        fun of(p: Photo) = PhotoEdit(p.rotate, Crop.of(p.crop), p.caption.orEmpty())
    }
}
