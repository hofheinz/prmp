package io.github.hofheinz.prmp.ui.pairing

import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class QrDecoderTest {
    private val uri = "prmp://pair?h=192.168.1.20&p=7443&fp=" + "ab".repeat(32) + "&c=0123456789"

    /** A camera-like frame: QR code in the middle, rows padded to [stride]. */
    private fun frame(text: String, w: Int, h: Int, stride: Int, inverted: Boolean = false): ByteArray {
        val m = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 300, 300)
        val y = ByteArray(stride * h) { 0xC0.toByte() }
        val ox = (w - m.width) / 2
        val oy = (h - m.height) / 2
        for (r in 0 until m.height) for (c in 0 until m.width) {
            val dark = m[c, r] != inverted
            y[(oy + r) * stride + ox + c] = if (dark) 0x10 else 0xF0.toByte()
        }
        return y
    }

    @Test
    fun decodesPaddedFrames() {
        val d = QrDecoder()
        assertEquals(uri, d.decode(frame(uri, 640, 480, 704), 704, 640, 480))
        assertEquals("inverted codes", uri, d.decode(frame(uri, 640, 480, 640, inverted = true), 640, 640, 480))
    }

    @Test
    fun emptyFrame() {
        assertNull(QrDecoder().decode(ByteArray(640 * 480) { 0x80.toByte() }, 640, 640, 480))
    }
}
