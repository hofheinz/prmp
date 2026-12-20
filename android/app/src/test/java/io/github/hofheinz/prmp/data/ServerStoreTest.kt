package io.github.hofheinz.prmp.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The one pairing of apps before 0.8.9 becomes the first of several. */
class ServerStoreTest {
    @Test
    fun singlePairingBecomesPairingOne() {
        val old = MemoryPrefs(
            "host" to "192.168.1.20", "port" to 7443, "fingerprint" to "ab".repeat(32),
            "token" to "ENCRYPTED", "device_id" to 7L, "role" to "admin",
        )
        val p = MemoryPrefs()
        ServerStore.migrate(p, old)
        assertEquals(
            mapOf(
                "1.host" to "192.168.1.20", "1.port" to 7443, "1.fingerprint" to "ab".repeat(32),
                "1.token" to "ENCRYPTED", "1.device_id" to 7L, "1.role" to "admin",
                "ids" to "1", "active" to 1L, "next_id" to 2L, "format" to ServerStore.FORMAT,
            ),
            p.map,
        )
        assertTrue(old.map.isEmpty())
        // Once only: a later pairing stays.
        p.map["2.host"] = "x"
        ServerStore.migrate(p, MemoryPrefs("host" to "y", "token" to "t", "fingerprint" to "f"))
        assertEquals("x", p.map["2.host"])
        assertEquals("192.168.1.20", p.map["1.host"])
    }

    @Test
    fun withoutPairingOnlyTheFormat() {
        val p = MemoryPrefs()
        ServerStore.migrate(p, MemoryPrefs())
        assertEquals(mapOf("format" to ServerStore.FORMAT), p.map)
    }
}
