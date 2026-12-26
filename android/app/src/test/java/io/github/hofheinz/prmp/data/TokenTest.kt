package io.github.hofheinz.prmp.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertThrows
import org.junit.Test

/** A stored token is decrypted when it is needed, not before. */
class TokenTest {
    @Test
    fun decryptedOnceWhenAskedFor() {
        var times = 0
        val t = Token("STORED") { times++; it.lowercase() }
        assertEquals("STORED", t.stored)
        assertEquals("Token", t.toString())
        assertEquals(Token("STORED") { error("not needed to compare") }, t)
        assertEquals(0, times)
        assertEquals("stored", t.text)
        assertEquals("stored", t.text)
        assertEquals(1, times)
    }

    @Test
    fun aFailureIsNotKept() {
        var broken = true
        val t = Token("STORED") { check(!broken) { "not now" }; "secret" }
        assertThrows(IllegalStateException::class.java) { t.text }
        broken = false
        assertEquals("secret", t.text)
    }

    @Test
    fun aNewOneIsAsGiven() {
        assertEquals("secret", Token("secret").text)
        assertEquals(null, Token("secret").stored)
        assertEquals(Token("secret"), Token("secret"))
        assertNotEquals(Token("secret"), Token("secret") { it })
    }
}
