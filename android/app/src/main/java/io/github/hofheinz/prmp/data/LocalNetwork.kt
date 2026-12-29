package io.github.hofheinz.prmp.data

import android.content.Context
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.InetAddresses
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import java.io.IOException
import java.net.ConnectException
import java.net.Inet6Address
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.UnknownHostException
import javax.net.SocketFactory

/**
 * Android 17 protects the local network: apps need the runtime permission
 * ACCESS_LOCAL_NETWORK (in the "Nearby devices" group) to reach devices
 * such as the player. Older versions need nothing.
 */
object LocalNetwork {
    const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"

    fun applies(): Boolean = Build.VERSION.SDK_INT >= 37

    fun missing(ctx: Context): Boolean =
        applies() && ctx.checkSelfPermission(PERMISSION) != PackageManager.PERMISSION_GRANTED

    /** A way to an address nearby: with [sockets] of the network it is in (null: Android's choice is right). */
    class Way(val sockets: SocketFactory?)

    /**
     * The way to [host], the number of an address nearby; null if it is none.
     * What is not nearby is not to be reached this way at all, so that a
     * code can never lead the app out of the house.
     *
     * Android sends everything through the network that has the internet,
     * which a Wi-Fi without it (that of a laptop, of a ship) is not.
     */
    fun way(ctx: Context, host: String): Way? {
        val to = try {
            InetAddresses.parseNumericAddress(host)
        } catch (_: IllegalArgumentException) {
            return null
        }
        if (to.isLoopbackAddress || to.isAnyLocalAddress || to.isMulticastAddress) return null
        val networks = ctx.getSystemService(ConnectivityManager::class.java)
        @Suppress("DEPRECATION") // All there are now; the way recommended reports them one after the other.
        val all = networks.allNetworks.toList()
        fun Network.has(transport: Int) = networks.getNetworkCapabilities(this)?.hasTransport(transport) == true
        val mobile = all.filter { it.has(NetworkCapabilities.TRANSPORT_CELLULAR) }
        val near = all.filter { !it.has(NetworkCapabilities.TRANSPORT_CELLULAR) && !it.has(NetworkCapabilities.TRANSPORT_VPN) }
        near.firstOrNull { n -> networks.getLinkProperties(n)?.linkAddresses.orEmpty().any { within(to, it.address, it.prefixLength) } }
            ?.let { return Way(it.socketFactory) }
        // This device's own hotspot is none of its networks.
        val outside = mobile.mapNotNull { networks.getLinkProperties(it)?.interfaceName }.toSet()
        val own = try {
            NetworkInterface.getNetworkInterfaces()?.toList().orEmpty().filter { it.name !in outside }.flatMap { it.interfaceAddresses }
        } catch (_: IOException) {
            emptyList()
        }
        if (own.any { within(to, it.address, it.networkPrefixLength.toInt()) }) return Way(null)
        // Behind the router of a larger house, but not in the internet.
        return if (isPrivate(to)) Way(near.firstOrNull()?.socketFactory) else null
    }

    /** Whether [a] is in the network of [length] bits around [net]. */
    internal fun within(a: InetAddress, net: InetAddress, length: Int): Boolean {
        val x = a.address
        val y = net.address
        // (A tunnel's network of one address has no neighbours.)
        if (x.size != y.size || length !in 1 until x.size * 8) return false
        return (0 until length).all { i -> ((x[i / 8].toInt() xor y[i / 8].toInt()) shr (7 - i % 8)) and 1 == 0 }
    }

    /** Whether [a] is one that is never in the internet. */
    internal fun isPrivate(a: InetAddress): Boolean =
        a.isSiteLocalAddress || (a is Inet6Address && a.address[0].toInt() and 0xfe == 0xfc)

    /** A short, technical description of why a connection failed. */
    fun describe(e: Throwable): String {
        var root: Throwable = e
        while (root.cause != null && root.cause !== root) root = root.cause!!
        val kind = when {
            e is SocketTimeoutException || root is SocketTimeoutException -> "timeout"
            e is ConnectException || root is ConnectException -> "refused/unreachable"
            e is NoRouteToHostException || root is NoRouteToHostException -> "no route"
            e is UnknownHostException -> "unknown host"
            root is SecurityException || root.message?.contains("EPERM") == true || root.message?.contains("EACCES") == true -> "blocked"
            e is IOException -> null
            else -> null
        }
        val msg = (root.message ?: e.message ?: root.javaClass.simpleName).take(160)
        return listOfNotNull(kind, msg).joinToString(": ")
    }
}
