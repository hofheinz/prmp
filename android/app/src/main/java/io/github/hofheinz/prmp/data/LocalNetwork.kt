package io.github.hofheinz.prmp.data

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import java.io.IOException
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.UnknownHostException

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
