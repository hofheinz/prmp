package io.github.hofheinz.prmp.ui.photos

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The frame around what is shown of a photo. */
class CropTest {
    private fun same(expected: Crop, actual: Crop) {
        val a = expected.run { listOf(left, top, right, bottom) }
        val b = actual.run { listOf(left, top, right, bottom) }
        assertTrue("$expected, but $actual", a.zip(b).all { (x, y) -> abs(x - y) < 0.0001f })
    }

    private fun inside(c: Crop) = assertTrue("$c", c.left >= 0 && c.top >= 0 && c.right <= 1 && c.bottom <= 1 && c.width > 0 && c.height > 0)

    @Test
    fun turnsWithThePhoto() {
        // The upper left corner of a photo is its upper right one after a turn clockwise.
        same(Crop(0.5f, 0f, 1f, 0.25f), Crop(0f, 0f, 0.25f, 0.5f).turned(right = true))
        same(Crop(0f, 0.75f, 0.5f, 1f), Crop(0f, 0f, 0.25f, 0.5f).turned(right = false))
        val c = Crop(0.1f, 0.2f, 0.7f, 0.5f)
        same(c, c.turned(true).turned(false))
        same(c, c.turned(true).turned(true).turned(true).turned(true))
        same(Crop.WHOLE, Crop.WHOLE.turned(true))
    }

    @Test
    fun takesAShapeWithinThePhoto() {
        // A photo in landscape, 3:2, for the TV: all of its width.
        val wide = PhotoEdit().shaped(CropShape.WIDE, 1.5f)
        same(Crop(0f, 0.078125f, 1f, 0.921875f), wide.crop)
        // One in portrait, 2:3: a strip across it.
        val tall = PhotoEdit().shaped(CropShape.WIDE, 2f / 3)
        assertEquals(16f / 9, tall.crop.width * 2 / (tall.crop.height * 3), 0.001f)
        // Near an edge it moves inwards.
        val low = PhotoEdit(crop = Crop(0f, 0.9f, 1f, 1f)).shaped(CropShape.WIDE, 1.5f)
        inside(low.crop)
        assertEquals(1f, low.crop.bottom, 0.0001f)
    }

    @Test
    fun keepsTheShapeWhenTurned() {
        val e = PhotoEdit().shaped(CropShape.WIDE, 1.5f).turned(right = true, aspect = 1.5f)
        assertEquals(90, e.rotate)
        // Turned, the photo is 2:3; the frame is 16:9 still.
        assertEquals(16f / 9, e.crop.width * 2 / (e.crop.height * 3), 0.001f)
        assertEquals(270, PhotoEdit().turned(right = false, aspect = 1.5f).rotate)
        assertEquals(0, PhotoEdit(rotate = 270).turned(right = true, aspect = 1.5f).rotate)
    }

    @Test
    fun followsTheFinger() {
        val c = Crop(0.2f, 0.2f, 0.8f, 0.8f)
        same(Crop(0.3f, 0.2f, 0.8f, 0.8f), c.dragged(CropGrip.LEFT, 0.1f, 0.4f, null))
        same(Crop(0.2f, 0.1f, 0.9f, 0.8f), c.dragged(CropGrip.TOP_RIGHT, 0.1f, -0.1f, null))
        // It moves as a whole, to the edge and no further.
        same(Crop(0.4f, 0f, 1f, 0.6f), c.dragged(CropGrip.MOVE, 0.7f, -0.5f, null))
        // An edge does not pass the one across.
        val narrow = c.dragged(CropGrip.LEFT, 0.9f, 0f, null)
        assertEquals(Crop.LEAST, narrow.width, 0.0001f)
        same(Crop(0.2f, 0.2f, 1f, 1f), c.dragged(CropGrip.BOTTOM_RIGHT, 5f, 5f, null))
    }

    @Test
    fun followsTheFingerInItsShape() {
        val ratio = 1.185f
        val start = Crop.WHOLE.shaped(ratio)
        for (g in CropGrip.entries) for (dx in listOf(-2f, -0.3f, 0f, 0.3f, 2f)) for (dy in listOf(-2f, -0.2f, 0f, 0.2f, 2f)) {
            val c = start.dragged(g, dx, dy, ratio)
            inside(c)
            assertEquals("$g by $dx, $dy", ratio, c.width / c.height, 0.01f)
        }
        // The corner across stays.
        val c = Crop(0.2f, 0.2f, 0.6f, 0.6f).dragged(CropGrip.BOTTOM_RIGHT, 0.1f, 0f, 1f)
        same(Crop(0.2f, 0.2f, 0.7f, 0.7f), c)
        same(Crop(0.1f, 0.1f, 0.6f, 0.6f), Crop(0.2f, 0.2f, 0.6f, 0.6f).dragged(CropGrip.TOP_LEFT, -0.1f, 0f, 1f))
    }

    @Test
    fun knowsWhatIsTaken() {
        val c = Crop(0.2f, 0.2f, 0.8f, 0.8f)
        assertEquals(CropGrip.MOVE, CropGrip.at(c, 0.5f, 0.5f, 0.05f, 0.05f))
        assertEquals(CropGrip.TOP_LEFT, CropGrip.at(c, 0.18f, 0.22f, 0.05f, 0.05f))
        assertEquals(CropGrip.RIGHT, CropGrip.at(c, 0.78f, 0.5f, 0.05f, 0.05f))
        assertEquals(CropGrip.BOTTOM, CropGrip.at(c, 0.5f, 0.84f, 0.05f, 0.05f))
        assertNull(CropGrip.at(c, 0.05f, 0.5f, 0.05f, 0.05f))
        // A small frame is still moved in its middle, however large the fingers.
        val small = Crop(0.4f, 0.4f, 0.5f, 0.5f)
        assertEquals(CropGrip.MOVE, CropGrip.at(small, 0.45f, 0.45f, 0.2f, 0.2f))
        assertEquals(CropGrip.TOP_LEFT, CropGrip.at(small, 0.41f, 0.41f, 0.2f, 0.2f))
    }

    @Test
    fun saysAllOfItPlainly() {
        assertEquals(listOf(0f, 0f, 1f, 1f), Crop(0.0004f, 0f, 1f, 0.9996f).toList())
        assertEquals(listOf(0.1f, 0.2f, 0.7f, 0.5f), Crop(0.1f, 0.2f, 0.7f, 0.5f).toList())
        assertEquals(Crop.WHOLE, Crop.of(null))
        assertEquals(Crop(0.1f, 0.2f, 0.7f, 0.5f), Crop.of(listOf(0.1f, 0.2f, 0.7f, 0.5f)))
        val e = PhotoEdit(caption = "On the way")
        assertFalse(e.differs(e.copy(caption = " On the way ", shape = CropShape.WIDE)))
        assertTrue(e.differs(e.copy(rotate = 90)))
        assertTrue(e.differs(e.copy(crop = Crop(0f, 0f, 0.5f, 1f))))
    }
}
