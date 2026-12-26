package io.github.hofheinz.prmp

import android.content.Context
import android.os.Build
import java.io.File
import java.io.PrintWriter
import java.io.StringWriter

/**
 * Keeps the stack trace of the last crash in the app's private storage, so
 * that it can be shown (and shared) on the next start. Nothing leaves the
 * device unless the user shares it. See [HangLog] for the app not responding.
 */
object CrashLog {
    private fun file(ctx: Context) = File(ctx.filesDir, "last-crash.txt")

    fun install(ctx: Context) {
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, e ->
            runCatching {
                val sw = StringWriter()
                PrintWriter(sw).use { pw ->
                    pw.print(header())
                    pw.println("Thread: ${thread.name}")
                    e.printStackTrace(pw)
                }
                file(ctx).writeText(sw.toString())
            }
            previous?.uncaughtException(thread, e)
        }
    }

    /** The first lines of a report: the versions of the app and of Android. */
    fun header(): String =
        "prmp ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})\n" +
            "Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}), ${Build.MANUFACTURER} ${Build.MODEL}\n"

    /** The report of the last crash, or null. Reads a file: not on the main thread. */
    fun read(ctx: Context): String? = runCatching { file(ctx).takeIf { it.exists() }?.readText() }.getOrNull()

    fun clear(ctx: Context) {
        file(ctx).delete()
    }
}
