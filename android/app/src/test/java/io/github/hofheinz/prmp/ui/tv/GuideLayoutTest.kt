package io.github.hofheinz.prmp.ui.tv

import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.ui.daysBetween
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate
import java.time.ZoneId
import java.util.Locale

class GuideLayoutTest {
    private val zone = ZoneId.of("Europe/Berlin")
    private val day = LocalDate.of(2026, 3, 10)

    private fun at(h: Int, m: Int = 0, d: LocalDate = day) = timeOn(d, h * 60 + m, zone)
    private fun p(from: Long, to: Long, title: String = "Beispiel") = Programme(start = from, stop = to, title = title)

    @Test
    fun partsFollowEachOther() {
        // Also on the days the clock changes.
        for (d in listOf(day, LocalDate.of(2026, 3, 28), LocalDate.of(2026, 3, 29), LocalDate.of(2026, 10, 24), LocalDate.of(2026, 10, 25))) {
            for ((a, b) in DayPart.entries.zipWithNext()) assertEquals(a.end(d, zone), b.start(d, zone))
            assertEquals(DayPart.EARLY.start(d.plusDays(1), zone), DayPart.NIGHT.end(d, zone))
            assertTrue(DayPart.entries.all { it.start(d, zone) < it.end(d, zone) })
        }
        assertEquals(DayPart.PRIME, partAt(day, at(20, 15), zone))
        assertEquals(DayPart.NIGHT, partAt(day, at(28, 59), zone))
        assertNull(partAt(day, at(29), zone))
        assertEquals(day, tvDay(at(28, 59), zone))
        assertEquals(day.plusDays(1), tvDay(at(29), zone))
    }

    @Test
    fun entriesOfAPart() {
        val list = listOf(p(at(19, 30), at(20)), p(at(20), at(20, 15)), p(at(20, 15), at(23, 30)), p(at(23, 30), at(24, 30)))
        assertEquals(listOf(at(20, 15)), entries(list, day, DayPart.PRIME, zone).map { it.programme.start })
        // What still runs is named, with what begins after it.
        val late = entries(list, day, DayPart.LATE, zone)
        assertEquals(listOf(at(20, 15) to true, at(23, 30) to false), late.map { it.programme.start to it.continued })
        // Half an hour of it is left at midnight, but nothing else comes.
        assertEquals(listOf(true), entries(list, day, DayPart.NIGHT, zone).map { it.continued })
        assertEquals(emptyList<Entry>(), entries(list, day, DayPart.MORNING, zone))
    }

    @Test
    fun theMainProgramme() {
        fun main(vararg list: Programme) = mainOf(list.map { Entry(it) }, day, zone)?.programme?.start
        assertEquals(at(20, 15), main(p(at(20, 5), at(20, 15)), p(at(20, 15), at(21, 45)), p(at(21, 45), at(22, 30))))
        // Something short first: the film after it.
        assertEquals(at(20, 40), main(p(at(20, 15), at(20, 40)), p(at(20, 40), at(22, 40))))
        assertNull(main())
        assertNull(mainOf(listOf(Entry(p(at(19), at(23)), continued = true)), day, zone))
    }

    private fun block(minutes: Int, main: Boolean = false, text: Int = 5) =
        Block(head = 30, short = 15, line = 12, textLines = text, textLine = 14, picture = 100, weight = minutes * 60L, main = main)

    @Test
    fun roomIsFilledByWeight() {
        val blocks = listOf(block(15), block(90, main = true), block(45))
        fun shown(room: Int) = fit(blocks, room, 10, 20).also { assertTrue("$room", height(blocks, it, 10) <= room) }
        // Times and titles first.
        assertEquals(List(3) { Shown() }, shown(120))
        // Then the main programme with its picture and text.
        assertEquals(listOf(Shown(), Shown(picture = true, textLines = 5), Shown()), shown(300))
        // In the end everything.
        assertEquals(List(3) { Shown(line = true, textLines = 5, picture = true) }, shown(2000))
        for (room in 120..1200 step 7) {
            val s = shown(room)
            // Never a single line of a longer text.
            assertTrue(s.all { it.textLines != 1 })
            assertTrue(s.all { it.head == Shown.Head.FULL })
        }
    }

    @Test
    fun tooFullIsCut() {
        val blocks = List(10) { block(if (it == 4) 60 else 5) }
        // One line each would do.
        val short = fit(blocks, 280, 10, 20)
        assertTrue(short.none { it.head == Shown.Head.NONE })
        assertEquals(Shown.Head.FULL, short[4].head)
        // Not even that: some are left out, with room for the note.
        val left = fit(blocks, 150, 10, 20)
        assertTrue(left.any { it.head == Shown.Head.NONE })
        assertEquals(Shown.Head.SHORT, left[4].head)
        assertTrue(height(blocks, left, 10) + 20 <= 150)
        // The rest of a programme from before stays.
        val rest = fit(listOf(Block(head = 30, fixed = true)) + blocks, 60, 10, 20)
        assertEquals(Shown.Head.FULL, rest[0].head)
    }

    @Test
    fun heightOfAPart() {
        assertEquals(0, partHeight(listOf(emptyList(), emptyList()), prime = false, gap = 10))
        val usual = List(9) { listOf(block(30), block(60)) }
        val h = partHeight(usual, prime = false, gap = 10)
        // Two titles, and one of them with its picture, line and text.
        assertEquals(2 * 40 + 100 + 12 + 3 * 14, h)
        // A channel of clips does not stretch it for all, nor does an empty one shrink it.
        assertEquals(h, partHeight(usual + listOf(List(60) { block(3) }, emptyList()), prime = false, gap = 10))
    }

    @Test
    fun timesAsPrinted() {
        fun print(h: Int, m: Int, hours24: Boolean, l: Locale) = printTime(at(h, m), hours24, l, zone)
        assertEquals("20.15", print(20, 15, true, Locale.GERMANY))
        assertEquals("20:15", print(20, 15, true, Locale.UK))
        assertEquals("8:15", print(20, 15, false, Locale.US))
        assertEquals("12:05", print(24, 5, false, Locale.US))
        assertEquals("0.05", print(24, 5, true, Locale.GERMANY))
    }

    @Test
    fun whatStandsUnderTheTitle() {
        val base = Programme(start = at(20, 15), stop = at(21, 45), title = "Der Beispielfall", kind = "film", year = 2022)
        fun of(p: Programme) = p.printed({ "Folge $it" }, zone)
        assertEquals(listOf("2022") to null, of(base))
        // ARD's "Spielfilm Deutschland 2022 +++".
        val ard = base.copy(desc = "Spielfilm Deutschland 2022 +++ Ein Fall\nohne Spuren.")
        assertEquals(listOf("Spielfilm Deutschland 2022") to "Ein Fall ohne Spuren.", of(ard))
        assertEquals(listOf("Teil 1", "2022") to "Ein Fall ohne Spuren.", of(ard.copy(subtitle = "Teil 1")))
        // Of this year: only films say so.
        assertEquals(listOf("2026"), of(base.copy(year = 2026)).first)
        assertEquals(listOf("2022"), of(base.copy(kind = "series")).first)
        assertEquals(emptyList<String>(), of(base.copy(kind = "series", year = 2026)).first)
        // Since when there is such a programme.
        assertEquals(emptyList<String>(), of(base.copy(kind = "news", year = 1954)).first)
        // Dates and seasons numbered by the year say nothing.
        for (date in listOf("27.12.2026", "Sendung vom 27.12.2026", "2026-12-27", "vom 1. 2. 26")) {
            assertEquals(date, listOf("2022"), of(base.copy(subtitle = date, episode = "S2026 E361")).first)
        }
        assertEquals(listOf("Der 1.1.2000 und danach", "S2 E3", "2022"), of(base.copy(subtitle = "Der 1.1.2000 und danach", episode = "S2 E3")).first)
        assertEquals(listOf("Folge 15", "2022"), of(base.copy(episode = "15")).first)
    }

    @Test
    fun namesAboveTheColumns() {
        assertEquals(listOf("Das Erste", "ZDF", "HD"), headNames(listOf("Das Erste HD", "ZDF hd", "HD")))
        // Both there: the names stay apart.
        assertEquals(listOf("Eins", "Eins HD", "Zwei"), headNames(listOf("Eins", "Eins HD", "Zwei UHD")))
        assertFalse(headNames(listOf("Kanal 4K")).first().contains("4K"))
    }

    /** Yesterday is not today (until 0.8.57 it was called that), also where the clocks change. */
    @Test
    fun daysFromToday() {
        val day = 86400L
        val hour = 3600L
        for (n in -3L..3L) for (change in listOf(-hour, 0L, hour)) {
            assertEquals(n, daysBetween(1_000_000, 1_000_000 + n * day + if (n == 0L) 0 else change))
        }
    }
}
