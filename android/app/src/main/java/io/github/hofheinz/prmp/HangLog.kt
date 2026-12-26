package io.github.hofheinz.prmp

import android.app.Activity
import android.app.ActivityManager
import android.app.Application
import android.app.ApplicationExitInfo
import android.content.Context
import android.os.Build
import android.os.Bundle
import android.os.Debug
import android.os.Handler
import android.os.Looper
import androidx.annotation.RequiresApi
import androidx.core.content.edit
import java.io.File
import java.io.InputStream
import java.util.Date
import java.util.concurrent.Semaphore

/**
 * Notes when the app stops responding (Android then offers to wait or to
 * close it, after 5 s for a touch), so that the cause can be found: what
 * the main thread was doing, kept in the app's private storage and shown
 * like a crash ([CrashLog]). Nothing leaves the device unless the user
 * shares it.
 *
 * Two sources: a thread of this app that has the main thread answer a
 * message twice a second while the app is on screen ([StuckJudge]), and,
 * if Android ended the app, its own record of that (Android 11 or newer,
 * see [exits]), which also covers the background (the widget).
 */
object HangLog {
    private const val STEP_MS = 500L
    /** The time of the last of Android's records already reported (preferences "reports"). */
    private const val SEEN = "exit_seen"

    private fun file(ctx: Context) = File(ctx.filesDir, "last-hang.txt")

    /** Watch the main thread from now on, while an activity is on screen. */
    fun install(app: Application) {
        val main = Looper.getMainLooper()
        val handler = Handler(main)
        // One permit while the app is on screen: the watching thread sleeps otherwise.
        val shown = Semaphore(0)
        app.registerActivityLifecycleCallbacks(object : Application.ActivityLifecycleCallbacks {
            private var started = 0
            override fun onActivityStarted(activity: Activity) {
                if (started++ == 0) shown.release()
            }
            override fun onActivityStopped(activity: Activity) {
                if (--started == 0) shown.acquireUninterruptibly()
            }
            override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {}
            override fun onActivityResumed(activity: Activity) {}
            override fun onActivityPaused(activity: Activity) {}
            override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
            override fun onActivityDestroyed(activity: Activity) {}
        })
        val judge = StuckJudge(STEP_MS)
        Thread({
            val answered = java.util.concurrent.atomic.AtomicBoolean(true)
            while (true) {
                if (answered.get()) {
                    shown.acquireUninterruptibly()
                    shown.release()
                    answered.set(false)
                    handler.post { answered.set(true) }
                }
                Thread.sleep(STEP_MS)
                val stuck = judge.step(answered.get()) { main.thread.stackTrace.asList() } ?: continue
                if (!Debug.isDebuggerConnected()) runCatching { file(app).writeText(CrashLog.header() + stuck.text()) }
            }
        }, "prmp-watch").apply { isDaemon = true }.start()
    }

    /** What is known of a hang and not reported yet, or null. Reads files: not on the main thread. */
    fun read(ctx: Context): String? {
        val own = runCatching { file(ctx).takeIf { it.exists() }?.readText() }.getOrNull()
        val android = if (Build.VERSION.SDK_INT >= 30) runCatching { exits(ctx) }.getOrNull() else null
        return listOfNotNull(own, android?.let { if (own == null) CrashLog.header() + it else it }).joinToString("\n\n").ifEmpty { null }
    }

    /** What [read] answered was shown. */
    fun clear(ctx: Context) {
        file(ctx).delete()
        reports(ctx).edit { putLong(SEEN, System.currentTimeMillis()) }
    }

    private fun reports(ctx: Context) = ctx.getSharedPreferences("reports", Context.MODE_PRIVATE)

    /** Android's newest record of having ended the app because it did not respond, if not reported yet. */
    @RequiresApi(30)
    private fun exits(ctx: Context): String? {
        val seen = reports(ctx).getLong(SEEN, 0)
        val exit = ctx.getSystemService(ActivityManager::class.java)
            .getHistoricalProcessExitReasons(ctx.packageName, 0, 0)
            .filter { it.reason == ApplicationExitInfo.REASON_ANR && it.timestamp > seen }
            .maxByOrNull { it.timestamp } ?: return null
        val threads = exit.traceInputStream?.use(::mainThread).orEmpty()
        return "Android ended the app at ${Date(exit.timestamp)}: ${exit.description.orEmpty()}\n$threads"
    }

    /**
     * The main thread's part of Android's record of all threads (the text
     * the runtime writes: a paragraph per thread, its first line the
     * quoted name), and that of the thread it waits for, if it says so.
     */
    internal fun mainThread(record: InputStream): String {
        val parts = ArrayList<List<String>>()
        var part = ArrayList<String>()
        var chars = 0
        record.bufferedReader().useLines { lines ->
            for (line in lines) {
                chars += line.length
                if (chars > RECORD_MAX) break
                if (line.isBlank()) {
                    if (part.isNotEmpty()) parts += part
                    part = ArrayList()
                } else {
                    part += line
                }
            }
        }
        if (part.isNotEmpty()) parts += part
        val main = parts.firstOrNull { it.first().startsWith("\"main\" ") } ?: return ""
        val holder = main.firstNotNullOfOrNull { HELD_BY.find(it) }?.groupValues?.get(1)
            ?.let { tid -> parts.firstOrNull { Regex("""^".*\btid=$tid\b""").containsMatchIn(it.first()) } }
        return listOfNotNull(main, holder).joinToString("\n\n") { p ->
            p.filterNot { it.startsWith("  | ") }.take(LINES_MAX).joinToString("\n")
        }
    }

    private const val RECORD_MAX = 4_000_000
    private const val LINES_MAX = 80
    private val HELD_BY = Regex("""held by thread (\d+)""")
}

/** The main thread did not answer for [ms] so far, or altogether if [over]; [doing]: where it was, with the time into it. */
internal class Stuck(val ms: Long, val over: Boolean, val doing: List<Pair<Long, List<StackTraceElement>>>) {
    fun text(): String = buildString {
        append("The app did not respond for ").append(ms / 1000.0).append(if (over) " s.\n" else " s or longer.\n")
        for ((at, stack) in doing) {
            append("\nAfter ").append(at / 1000.0).append(" s:\n")
            stack.forEach { append("    at ").append(it).append('\n') }
        }
    }
}

/**
 * Judges whether the main thread is stuck, from one look every [stepMs].
 * It counts looks, not the clock: Android stops all of an app's threads at
 * once while it is in the background, which must not count.
 */
internal class StuckJudge(private val stepMs: Long) {
    private var waiting = 0
    private val doing = ArrayList<Pair<Long, List<StackTraceElement>>>()

    /**
     * One look: whether the main thread has [answered] the message sent to
     * it, and its [stack] if not. Something to write down once it did not
     * for [REPORT_MS], again as that goes on, and when it is over.
     */
    fun step(answered: Boolean, stack: () -> List<StackTraceElement>): Stuck? {
        if (answered) {
            val stuck = if (waiting * stepMs >= REPORT_MS) Stuck((waiting + 1) * stepMs, over = true, doing.toList()) else null
            waiting = 0
            doing.clear()
            return stuck
        }
        waiting++
        val ms = waiting * stepMs
        if (ms >= LOOK_MS && doing.size < LOOKS) {
            val now = stack()
            if (doing.lastOrNull()?.second != now) doing += ms to now
        }
        return if (ms >= REPORT_MS && ms % REPORT_MS == 0L) Stuck(ms, over = false, doing.toList()) else null
    }

    companion object {
        /** From here on its stack is kept (each different one, up to [LOOKS]). */
        const val LOOK_MS = 1_500L
        const val LOOKS = 8
        /** Android's own limit for a touch. */
        const val REPORT_MS = 5_000L
    }
}
