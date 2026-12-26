package io.github.hofheinz.prmp.ui.tv

import io.github.hofheinz.prmp.api.Programme
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId

// How the illustrated TV guide (GuidePage.kt) arranges a day: which
// programmes go into which part of the day, how high each part is, and which
// pictures and texts fit. Without anything of Android, for tests.

/** The TV's day begins at five in the morning. */
internal const val TV_DAY_HOUR = 5

/**
 * The parts of a TV day, in order. A part begins at the same height for all
 * channels, which keeps the columns roughly in step. [minutes]: its start,
 * after midnight (24 * 60 and more: of the next day).
 */
enum class DayPart(val minutes: Int) {
    EARLY(TV_DAY_HOUR * 60),
    MORNING(9 * 60),
    AFTERNOON(13 * 60),
    EARLY_EVENING(17 * 60),

    /** With what begins at 20:15 (some channels: 20:05 or 20:10). */
    PRIME(20 * 60 + 5),
    LATE(21 * 60 + 55),
    NIGHT(24 * 60),
}

/** The TV day [t] (Unix seconds) belongs to. */
internal fun tvDay(t: Long, zone: ZoneId = ZoneId.systemDefault()): LocalDate =
    Instant.ofEpochSecond(t).atZone(zone).minusHours(TV_DAY_HOUR.toLong()).toLocalDate()

/** [minutes] after midnight of [day], as on the clock (also on days with 23 or 25 hours). */
internal fun timeOn(day: LocalDate, minutes: Int, zone: ZoneId = ZoneId.systemDefault()): Long =
    day.plusDays((minutes / 1440).toLong()).atTime(LocalTime.of(minutes % 1440 / 60, minutes % 60)).atZone(zone).toEpochSecond()

internal fun DayPart.start(day: LocalDate, zone: ZoneId = ZoneId.systemDefault()): Long = timeOn(day, minutes, zone)

/** Where [part] ends: at the next one, the last at the end of the TV day. */
internal fun DayPart.end(day: LocalDate, zone: ZoneId = ZoneId.systemDefault()): Long =
    DayPart.entries.getOrNull(ordinal + 1)?.start(day, zone) ?: DayPart.EARLY.start(day.plusDays(1), zone)

/** The part of [day] that [t] is in, or null on another day. */
internal fun partAt(day: LocalDate, t: Long, zone: ZoneId = ZoneId.systemDefault()): DayPart? =
    DayPart.entries.firstOrNull { t >= it.start(day, zone) && t < it.end(day, zone) }

/** An entry of a column: a programme, or ([continued]) the rest of one that began in an earlier part. */
internal data class Entry(val programme: Programme, val continued: Boolean = false)

/** A gap at the start of a part this long names what still runs. */
private const val CONTINUES_S = 20 * 60L

/** A channel's programmes in [part] of [day]: those that begin in it. */
internal fun entries(programmes: List<Programme>, day: LocalDate, part: DayPart, zone: ZoneId = ZoneId.systemDefault()): List<Entry> {
    val from = part.start(day, zone)
    val to = part.end(day, zone)
    val own = programmes.filter { it.start in from until to }.map { Entry(it) }
    val open = minOf(own.firstOrNull()?.programme?.start ?: to, to)
    val before = programmes.lastOrNull { it.start < from && it.stop > from + CONTINUES_S }?.takeIf { open - from >= CONTINUES_S }
    return listOfNotNull(before?.let { Entry(it, continued = true) }) + own
}

/** The main programme of the evening among [list]: the one on at 20:30, unless another is twice as long. */
internal fun mainOf(list: List<Entry>, day: LocalDate, zone: ZoneId = ZoneId.systemDefault()): Entry? {
    val at = timeOn(day, 20 * 60 + 30, zone)
    return list.filter { !it.continued }.maxByOrNull { (it.programme.stop - it.programme.start) * if (it.programme.runsAt(at)) 2 else 1 }
}

/**
 * How high the pieces of an entry are, in pixels. What it cannot do without
 * is its [head] (time and title); the rest is shown where there is room.
 */
internal class Block(
    /** Time and title. */
    val head: Int,
    /** The same cut to one line. */
    val short: Int = head,
    /** Second line (subtitle, episode, year), or 0. */
    val line: Int = 0,
    /** Lines of the description, and the height of one. */
    val textLines: Int = 0,
    val textLine: Int = 0,
    /** The picture with the heading that goes with it, or 0. */
    val picture: Int = 0,
    /** The longer a programme, the sooner it gets a picture and a text. */
    val weight: Long = 0,
    /** The main programme of the evening: more text, before the others. */
    val main: Boolean = false,
    /** Always shown whole (the rest of a programme from before). */
    val fixed: Boolean = false,
)

/** What is shown of a [Block]. */
internal data class Shown(
    val head: Head = Head.FULL,
    val line: Boolean = false,
    val textLines: Int = 0,
    val picture: Boolean = false,
) {
    enum class Head { FULL, SHORT, NONE }

    fun height(b: Block): Int = when (head) {
        Head.NONE -> 0
        Head.SHORT -> b.short
        Head.FULL -> b.head
    } + (if (line) b.line else 0) + textLines * b.textLine + if (picture) b.picture else 0
}

/** The height of the shown blocks with [gap] after each. */
internal fun height(blocks: List<Block>, shown: List<Shown>, gap: Int): Int =
    blocks.indices.sumOf { i -> if (shown[i].head == Shown.Head.NONE) 0 else shown[i].height(blocks[i]) + gap }

private const val MAIN_LINES = 7
private const val FIRST_LINES = 3
private const val MORE_LINES = 12

/** Programmes shorter than this get a picture only when nothing else is left to show. */
private const val SHORT_S = 25 * 60L

/**
 * Fill [room] with what is worth most: every entry's time and title, then a
 * picture for the longest programme, second lines, short texts, more
 * pictures, longer texts. With too little room for the titles alone, titles
 * are cut to one line, the shortest programmes first, and then left out; the
 * place for a note about them ([more] high) is kept free.
 */
internal fun fit(blocks: List<Block>, room: Int, gap: Int, more: Int): List<Shown> {
    val shown = MutableList(blocks.size) { Shown() }
    var used = height(blocks, shown, gap)
    fun set(i: Int, s: Shown): Boolean {
        val then = used - shown[i].height(blocks[i]) + s.height(blocks[i])
        if (then > room) return false
        used = then
        shown[i] = s
        return true
    }
    val byWeight = blocks.indices.sortedByDescending { blocks[it].weight }
    if (used > room) {
        val light = byWeight.reversed().filter { !blocks[it].fixed }
        for (i in light) {
            if (used <= room) break
            shown[i] = Shown(Shown.Head.SHORT)
            used = height(blocks, shown, gap)
        }
        var left = false
        for (i in light) {
            if (used + (if (left) more else 0) <= room) break
            shown[i] = Shown(Shown.Head.NONE)
            left = true
            used = height(blocks, shown, gap)
        }
        return shown
    }
    fun text(i: Int, max: Int) {
        val b = blocks[i]
        if (b.textLines == 0) return
        val want = minOf(b.textLines, max)
        val free = if (b.textLine > 0) shown[i].textLines + (room - used) / b.textLine else 0
        val lines = minOf(want, free)
        // A single line of a longer text says nothing.
        if (lines > shown[i].textLines && (lines >= 2 || lines == b.textLines)) set(i, shown[i].copy(textLines = lines))
    }
    fun picture(i: Int): Boolean = blocks[i].picture > 0 && !shown[i].picture && set(i, shown[i].copy(picture = true))
    val free = byWeight.filter { !blocks[it].fixed }
    free.filter { blocks[it].main }.forEach { picture(it); text(it, MAIN_LINES) }
    if (shown.none { it.picture }) free.firstOrNull { blocks[it].picture > 0 }?.let(::picture)
    for (i in free) if (blocks[i].line > 0) set(i, shown[i].copy(line = true))
    for (i in free) text(i, FIRST_LINES)
    for (i in free) if (blocks[i].weight >= SHORT_S) picture(i)
    for (i in free) text(i, MORE_LINES)
    for (i in free) picture(i)
    return shown
}

/**
 * The height of a part of the day: enough for the times and titles of the
 * fullest column, and in most columns for a picture (of the main programme
 * with its text: [prime]). One channel with dozens of short programmes does
 * not stretch it for all: its column is cut short instead (see [fit]).
 */
internal fun partHeight(columns: List<List<Block>>, prime: Boolean, gap: Int): Int {
    val filled = columns.filter { it.isNotEmpty() }
    if (filled.isEmpty()) return 0
    val titles = filled.map { c -> c.sumOf { it.head + gap } }.sorted()
    val wishes = filled.map { c ->
        val best = c.filter { it.picture > 0 }.maxByOrNull { if (it.main) Long.MAX_VALUE else it.weight }
        val lines = if (prime) MAIN_LINES else FIRST_LINES
        c.sumOf { it.head + gap } + (best?.let { it.picture + it.line + minOf(it.textLines, lines) * it.textLine } ?: 0)
    }.sorted()
    val typical = titles[titles.size / 2]
    val fullest = minOf(titles.last(), typical * 7 / 4)
    // Two in three columns get what they wish for, in the evening three in four.
    val rank = if (prime) (wishes.size - 1) * 3 / 4 else (wishes.size - 1) * 2 / 3
    return maxOf(fullest, wishes[rank])
}
