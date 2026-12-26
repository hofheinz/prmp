package io.github.hofheinz.prmp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** What is noted when the app does not respond. */
class HangLogTest {
    private fun at(line: Int) = listOf(StackTraceElement("Screen", "draw", "Screen.kt", line))

    @Test
    fun aShortWaitIsNoHang() {
        val judge = StuckJudge(500)
        repeat(3) {
            repeat(9) { assertNull(judge.step(answered = false) { at(1) }) }
            assertNull(judge.step(answered = true) { error("not asked for") })
        }
    }

    @Test
    fun aHangIsReportedWhileItLastsAndWhenItIsOver() {
        val judge = StuckJudge(500)
        val said = (1..21).mapNotNull { look -> judge.step(answered = false) { at(if (look < 6) 1 else 2) } }
        assertEquals(listOf(5_000L, 10_000L), said.map { it.ms })
        assertTrue(said.none { it.over })
        // Each place once, with the time it was first seen there.
        assertEquals(listOf(1_500L to at(1), 3_000L to at(2)), said.last().doing)
        val over = judge.step(answered = true) { error("not asked for") }!!
        assertTrue(over.over)
        assertEquals(11_000L, over.ms)
        assertTrue(over.text(), over.text().startsWith("The app did not respond for 11.0 s.\n\nAfter 1.5 s:\n    at Screen.draw(Screen.kt:1)\n"))
        // And the next one starts anew.
        assertNull(judge.step(answered = false) { at(3) })
        assertNull(judge.step(answered = true) { at(3) })
    }

    /** The form of Android's record, with made-up threads. */
    private val record = """
        ----- pid 4711 at 2026-01-02 03:04:05.000000000+0100 -----
        Cmd line: example.app


        suspend all histogram:	Sum: 1ms
        DALVIK THREADS (3):
        "Signal Catcher" daemon prio=10 tid=6 Runnable
          | group="system" sCount=0
          native: #00 pc 000 /apex/libart.so

        "main" prio=5 tid=1 Blocked
          | group="main" sCount=1 ucsCount=0 flags=1 obj=0x7 self=0xb4
          | sysTid=4711 nice=-10 cgrp=top-app sched=0/0 handle=0x7
          at example.Store.read(Store.kt:10)
          - waiting to lock <0x0abc> (a example.Store) held by thread 14
          at example.Main.onCreate(Main.kt:20)

        "worker" prio=5 tid=14 TimedWaiting
          | group="main" sCount=1
          at java.lang.Thread.sleep(Native method)
          at example.Store.write(Store.kt:30)
          - locked <0x0abc> (a example.Store)

        "other" prio=5 tid=140 Waiting
          at example.Other.run(Other.kt:1)

        ----- end 4711 -----
    """.trimIndent()

    @Test
    fun theMainThreadAndTheOneItWaitsFor() {
        val text = HangLog.mainThread(record.byteInputStream())
        assertTrue(text, text.startsWith("\"main\" prio=5 tid=1 Blocked\n  at example.Store.read(Store.kt:10)\n"))
        assertTrue(text, "\n\n\"worker\" prio=5 tid=14 TimedWaiting\n  at java.lang.Thread.sleep" in text)
        assertFalse(text, "other" in text || "Signal Catcher" in text || "sysTid" in text)
    }

    @Test
    fun aRecordWithoutTheMainThread() {
        assertEquals("", HangLog.mainThread("".byteInputStream()))
        assertEquals("", HangLog.mainThread("\n\nnothing of use\n\n\n".byteInputStream()))
    }
}
