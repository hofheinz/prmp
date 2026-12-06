package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.data.PairingInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PairingInfoTest {
    private val fp = "ab".repeat(32)

    @Test
    fun parsesQrFields() {
        val p = PairingInfo.fromParts("192.168.1.20", "7443", fp, "abcd-efgh-jk")!!
        assertEquals("192.168.1.20", p.host)
        assertEquals(7443, p.port)
        assertEquals(fp, p.fingerprint)
        assertEquals("ABCDEFGHJK", p.code)
    }

    @Test
    fun ipv6HostLosesBrackets() {
        assertEquals("fd00::5", PairingInfo.fromParts("[fd00::5]", "7443", fp, "ABCDEFGHJK")!!.host)
    }

    @Test
    fun normalizesCodeLikeTheServer() {
        // O -> 0, I/L -> 1, separators and spaces dropped, case-insensitive.
        assertEquals("01100ABCDE", PairingInfo.normalizeCode("oil o0 abcde"))
        assertEquals("ABCDE12345", PairingInfo.normalizeCode("abcde-12345"))
    }

    @Test
    fun rejectsBadInput() {
        assertNull(PairingInfo.fromParts(null, "7443", fp, "ABCDEFGHJK"))
        assertNull(PairingInfo.fromParts("h", "7443", fp, "SHORT"))
        assertNull(PairingInfo.fromParts("h", "7443", "nothex", "ABCDEFGHJK"))
    }

    @Test
    fun defaultPortAndMissingFingerprint() {
        val p = PairingInfo.fromParts("pi", null, null, "ABCDEFGHJK")!!
        assertEquals(PairingInfo.DEFAULT_PORT, p.port)
        assertNull(p.fingerprint)
    }
}
