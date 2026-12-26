package io.github.hofheinz.prmp

import io.github.hofheinz.prmp.api.PinnedTrustManager
import io.github.hofheinz.prmp.api.pinnedClient
import io.github.hofheinz.prmp.data.Token
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.Request
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import java.io.IOException

/** The client must talk to the pinned certificate only, whatever the host name. */
class PinnedTlsTest {
    private val serverCert = HeldCertificate.Builder().commonName("prmp").build()
    private val server = MockWebServer()

    @Before
    fun start() {
        server.useHttps(HandshakeCertificates.Builder().heldCertificate(serverCert).build().sslSocketFactory())
        server.start()
    }

    @After
    fun stop() = server.close()

    private val pin get() = PinnedTrustManager.fingerprint(serverCert.certificate.encoded)

    @Test
    fun acceptsPinnedCertificateAndSendsToken() {
        server.enqueue(MockResponse.Builder().body("{}").build())
        val (http, _) = pinnedClient(pin, token = Token("secret"))
        http.newCall(Request.Builder().url(server.url("/api/v1/status")).build()).execute().use {
            assertEquals(200, it.code)
        }
        assertEquals("Bearer secret", server.takeRequest().headers["Authorization"])
    }

    @Test
    fun rejectsOtherCertificate() {
        server.enqueue(MockResponse.Builder().body("{}").build())
        val other = PinnedTrustManager.fingerprint(HeldCertificate.Builder().build().certificate.encoded)
        val (http, _) = pinnedClient(other, token = Token("secret"))
        try {
            http.newCall(Request.Builder().url(server.url("/api/v1/status")).build()).execute().close()
            fail("connection to an unpinned certificate must fail")
        } catch (e: IOException) {
            // Expected; and the token was never sent.
            assertEquals(0, server.requestCount)
        }
    }

    @Test
    fun probeRecordsFingerprint() {
        server.enqueue(MockResponse.Builder().code(401).build())
        val (http, tm) = pinnedClient(null)
        http.newCall(Request.Builder().url(server.url("/")).build()).execute().close()
        assertEquals(pin, tm.seen)
    }

    @Test
    fun shortFingerprintMatchesPrmpctl() {
        val s = PinnedTrustManager.short("0123456789abcdef".repeat(4))
        assertEquals("0123 4567 89AB CDEF 0123 4567 89AB CDEF", s)
        assertTrue(s.length == 39)
    }
}
