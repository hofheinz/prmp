package io.github.hofheinz.prmp.api

import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.X509TrustManager

/**
 * Trusts exactly one certificate: the player's self-signed certificate whose
 * SHA-256 fingerprint (of the DER encoding) was pinned at pairing time.
 * There is no CA and no hostname check; the pin is the identity.
 *
 * With [expected] = null the manager accepts any certificate and records it
 * in [seen]; this is used only to show the fingerprint for manual pairing,
 * and such a connection never carries a token.
 *
 * Contract: only the leaf certificate counts (its chain, dates and names are
 * not looked at, as the player's certificate is self-signed); [expected] is
 * 64 hex digits, compared in constant time and case-insensitively. A
 * mismatch fails the handshake with a [CertificateException], so no request
 * (and no token) is sent. Thread-safe: handshakes may run in parallel.
 */
class PinnedTrustManager(private val expected: String?) : X509TrustManager {
    /** The fingerprint of the certificate met last, also when it did not match; null before any handshake. */
    @Volatile
    var seen: String? = null
        private set

    /** Accepts the chain only if its leaf has the [expected] fingerprint (any leaf without one). */
    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        val leaf = chain?.firstOrNull() ?: throw CertificateException("no server certificate")
        val fp = fingerprint(leaf.encoded)
        seen = fp
        if (expected != null && !MessageDigest.isEqual(fp.toByteArray(), expected.lowercase().toByteArray())) {
            throw CertificateException("certificate fingerprint mismatch")
        }
    }

    /** The player never asks for a client certificate; the token is the client's identity. */
    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) =
        throw CertificateException("client certificates are not used")

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()

    /** A socket factory whose connections trust only this manager. */
    fun socketFactory(): SSLSocketFactory {
        val ctx = SSLContext.getInstance("TLSv1.3")
        ctx.init(null, arrayOf(this), null)
        return ctx.socketFactory
    }

    companion object {
        /** SHA-256 of a certificate's DER encoding, as 64 lower-case hex digits (as `prmpctl pair` and the QR code give it). */
        fun fingerprint(der: ByteArray): String =
            MessageDigest.getInstance("SHA-256").digest(der).joinToString("") { "%02x".format(it) }

        /** The short form `prmpctl pair` prints: first 32 hex digits, upper case, in groups of 4. */
        fun short(fp: String): String = fp.take(32).uppercase().chunked(4).joinToString(" ")
    }
}
