package io.github.hofheinz.prmp.data

import org.junit.Assert.assertEquals
import org.junit.Test

class PhotoExportTest {
    @Test
    fun namesOfFiles() {
        fun name(name: String, type: String, vararg taken: String) = exportName(name, type, taken.toSet())
        assertEquals("IMG_1.heic", name("IMG_1.heic", "image/heic"))
        assertEquals("IMG_1.HEIC", name("IMG_1.HEIC", "image/heic"))
        assertEquals("IMG_1.jpg", name("IMG_1.heic", "image/jpeg"))
        assertEquals("IMG_1.JPEG", name("IMG_1.JPEG", "image/jpeg"))
        assertEquals("a.b.png", name("a.b.png", "image/png"))
        assertEquals("sea.jpg", name("sea", "image/jpeg"))
        assertEquals("photo.jpg", name(".jpg", "image/jpeg"))
        // Two photos of different folders, and a HEIC beside a JPEG of the same name.
        assertEquals("IMG_1 (2).jpg", name("IMG_1.heic", "image/jpeg", "img_1.jpg"))
        assertEquals("IMG_1 (3).JPG", name("IMG_1.JPG", "image/jpeg", "img_1.jpg", "img_1 (2).jpg"))
    }
}
