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
 */
class PinnedTrustManager(private val expected: String?) : X509TrustManager {
    @Volatile
    var seen: String? = null
        private set

    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        val leaf = chain?.firstOrNull() ?: throw CertificateException("no server certificate")
        val fp = fingerprint(leaf.encoded)
        seen = fp
        if (expected != null && !MessageDigest.isEqual(fp.toByteArray(), expected.lowercase().toByteArray())) {
            throw CertificateException("certificate fingerprint mismatch")
        }
    }

    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) =
        throw CertificateException("client certificates are not used")

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()

    fun socketFactory(): SSLSocketFactory {
        val ctx = SSLContext.getInstance("TLSv1.3")
        ctx.init(null, arrayOf(this), null)
        return ctx.socketFactory
    }

    companion object {
        fun fingerprint(der: ByteArray): String =
            MessageDigest.getInstance("SHA-256").digest(der).joinToString("") { "%02x".format(it) }

        /** The short form `prmpctl pair` prints: first 32 hex digits, upper case, in groups of 4. */
        fun short(fp: String): String = fp.take(32).uppercase().chunked(4).joinToString(" ")
    }
}
