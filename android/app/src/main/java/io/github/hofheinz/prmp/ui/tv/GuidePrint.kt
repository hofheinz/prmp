package io.github.hofheinz.prmp.ui.tv

import androidx.annotation.StringRes
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Programme
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.util.Locale

// The look of the illustrated TV guide (type, colours) and setting a page of
// it: measuring the texts and placing them in the columns. All of it runs in
// the background; the screen (GuidePage.kt) draws what is placed here.

/** Roboto Condensed (OFL, see assets/licenses): narrow, as in printed TV guides. */
@OptIn(androidx.compose.ui.text.ExperimentalTextApi::class)
internal val Condensed = FontFamily(
    listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.Bold, FontWeight.ExtraBold).map {
        Font(R.font.roboto_condensed, it, variationSettings = FontVariation.Settings(FontVariation.weight(it.weight)))
    },
)

/** What kind of programme it is, as the player says (`kind`); the first ones have a colour of their own. */
internal enum class Kind(val key: String, @param:StringRes val label: Int, val light: Color?, val dark: Color?) {
    FILM("film", R.string.guide_kind_film, Color(0xFFB3202C), Color(0xFFFF8F96)),
    SERIES("series", R.string.guide_kind_series, Color(0xFF1F5C99), Color(0xFF93C2F5)),
    DOCUMENTARY("documentary", R.string.guide_kind_documentary, Color(0xFF7A5200), Color(0xFFE2B768)),
    SPORT("sport", R.string.guide_kind_sport, Color(0xFF1C6B3A), Color(0xFF7FCF9C)),
    SHOW("show", R.string.guide_kind_show, Color(0xFF7A2E86), Color(0xFFDDA0E8)),
    CHILDREN("children", R.string.guide_kind_children, Color(0xFFA34700), Color(0xFFFFB484)),
    MUSIC("music", R.string.guide_kind_music, Color(0xFF00666A), Color(0xFF72D0D4)),
    NEWS("news", R.string.guide_kind_news, null, null),
    MAGAZINE("magazine", R.string.guide_kind_magazine, null, null),
}

internal val Programme.kindOf: Kind? get() = Kind.entries.firstOrNull { it.key == kind }

/** The colours of the page. */
internal data class PageColors(
    val dark: Boolean,
    val page: Color,
    val ink: Color,
    val grey: Color,
    val rule: Color,
    /** The channels' names on top. */
    val head: Color,
    val onHead: Color,
    /** The headings of the parts of the day, and of the evening at 20:15. */
    val bar: Color,
    val onBar: Color,
    val primeBar: Color,
    val onPrimeBar: Color,
    val prime: Color,
    /** The programme on now, a planned recording. */
    val now: Color,
    val picture: Color,
) {
    fun of(kind: Kind?): Color = (if (dark) kind?.dark else kind?.light) ?: ink

    companion object {
        val LIGHT = PageColors(
            dark = false, page = Color.White, ink = Color(0xFF161616), grey = Color(0xFF595959), rule = Color(0xFFC9C9C9),
            head = Color(0xFF161616), onHead = Color.White, bar = Color(0xFFE9E9E9), onBar = Color(0xFF161616),
            primeBar = Color(0xFFFFD83D), onPrimeBar = Color(0xFF161616), prime = Color(0xFFFFF8DC), now = Color(0xFFC4161C), picture = Color(0xFFE2E2E2),
        )
        val DARK = PageColors(
            dark = true, page = Color(0xFF121212), ink = Color(0xFFEDEDED), grey = Color(0xFFABABAB), rule = Color(0xFF3A3A3A),
            head = Color(0xFF2E2E2E), onHead = Color.White, bar = Color(0xFF242424), onBar = Color(0xFFEDEDED),
            primeBar = Color(0xFFE6BE22), onPrimeBar = Color(0xFF161616), prime = Color(0xFF231F10), now = Color(0xFFFF5A5F), picture = Color(0xFF2A2A2A),
        )
    }
}

/** A time as printed: "20.15" in German, else "20:15"; "8:15" with 12 hours (the part of the day says which). */
internal fun printTime(t: Long, hours24: Boolean, locale: Locale, zone: ZoneId = ZoneId.systemDefault()): String {
    val z = Instant.ofEpochSecond(t).atZone(zone)
    val h = if (hours24) z.hour else (z.hour + 11) % 12 + 1
    val minutes = z.minute.toString().padStart(2, '0')
    return "$h${if (hours24 && locale.language == "de") "." else ":"}$minutes"
}

/**
 * What is printed under a programme's title: the second line's parts and the
 * text. ARD's texts begin with "Spielfilm Deutschland 2022 +++": that is for
 * the second line, unless it has something better. The year only where it
 * says something: for a film, and for an episode or documentary that is
 * older than this showing.
 */
internal fun Programme.printed(episodeWord: (String) -> String, zone: ZoneId = ZoneId.systemDefault()): Pair<List<String>, String?> {
    val text = desc?.replace(Regex("\\s*\\n\\s*"), " ")?.trim()
    val cut = text?.indexOf("+++") ?: -1
    val intro = if (cut in 1..100) text!!.substring(0, cut).trim() else null
    val name = subtitle?.takeUnless { DATE.matches(it.trim()) } ?: intro
    val shown = year?.takeIf { y ->
        val said = "$title $name".contains(y.toString())
        !said && (kindOf == Kind.FILM || kindOf in MADE_ONCE && y < Instant.ofEpochSecond(start).atZone(zone).year)
    }
    return listOfNotNull(
        name,
        // Seasons numbered by the year say no more than the date.
        episode?.takeUnless { YEARLY.containsMatchIn(it) }?.let { if (it.all(Char::isDigit)) episodeWord(it) else it },
        shown?.toString(),
    ) to (if (intro != null) text!!.substring(cut + 3).trim() else text)?.ifEmpty { null }
}

/** Of these the year tells when this one was made; of others, often, when the first one was. */
private val MADE_ONCE = setOf(Kind.SERIES, Kind.DOCUMENTARY, Kind.MUSIC)

/** Subtitles that are only the day of the programme. */
private val DATE = Regex("(?:[\\p{L} ]{0,20}[ :])?(?:\\d{1,2}\\. ?\\d{1,2}\\. ?(?:\\d{4}|\\d{2})|\\d{4}-\\d{2}-\\d{2})")
private val YEARLY = Regex("^S(?:19|20)\\d{2}\\b")

/** Channel names for the heads of the columns: without "HD", where that does not tell two channels apart. */
internal fun headNames(names: List<String>): List<String> {
    val short = names.map { it.trim().replace(Regex("\\s+(U?HD|4K)$", RegexOption.IGNORE_CASE), "").ifEmpty { it } }
    val count = short.groupingBy { it.lowercase() }.eachCount()
    return names.mapIndexed { i, n -> if (count[short[i].lowercase()] == 1) short[i] else n }
}

/** The words of the page in the app's language. */
internal class PageWords(
    val kinds: Map<Kind, String>,
    /** "Episode 15". */
    val episode: (String) -> String,
    /** "till 21:45". */
    val until: (String) -> String,
    val hours24: Boolean,
    val locale: Locale,
) {
    fun time(t: Long) = printTime(t, hours24, locale)
}

/** A programme as placed on the page; heights and places in pixels, from the top of its part. */
internal class Placed(
    val entry: Entry,
    val y: Int,
    val height: Int,
    val picture: Int,
    /** Texts with their places from the top of this. */
    val texts: List<Pair<TextLayoutResult, Int>>,
    /** Where its title begins (beside it: the recording dot). */
    val titleY: Int,
)

/** A channel's part of the day: what is placed, and how many programmes had no room. */
internal class PlacedPart(val list: List<Placed>, val left: Int)

/** Where the parts of the day begin and end on the page. */
internal class PageParts(val parts: List<Part>) {
    class Part(val part: DayPart, /** Its heading. */ val top: Int, val bar: Int, val height: Int) {
        /** Where its columns begin. */
        val content: Int get() = top + bar
        val bottom: Int get() = content + height
    }

    val height: Int get() = parts.lastOrNull()?.bottom ?: 0
    operator fun get(p: DayPart): Part? = parts.firstOrNull { it.part == p }
}

/**
 * Sets the columns of [day], [width] wide: [parts] first, over all channels,
 * then each channel ([column]) when it is needed.
 */
internal class PageSetter(
    private val measurer: TextMeasurer,
    private val density: Density,
    private val width: Dp,
    narrow: Boolean,
    private val colors: PageColors,
    private val words: PageWords,
    private val day: LocalDate,
) {
    private val scale = if (narrow) 1f else 1.1f
    private fun px(d: Dp): Int = with(density) { d.roundToPx() }
    private val inner = px(width - PAD_START - PAD_END).coerceAtLeast(1)
    private val gap = px(if (narrow) 7.dp else 9.dp)
    private val under = px(4.dp)
    private val small = px(1.dp)
    private val pictureHeight = (inner * 0.62f).toInt()
    private val mainPictureHeight = (inner * 0.7f).toInt()

    private fun style(size: Float, line: Float, weight: FontWeight, color: Color) = TextStyle(
        fontFamily = Condensed, fontSize = (size * scale).sp, lineHeight = (line * scale).sp, fontWeight = weight, color = color,
    )

    private val title = style(13.5f, 16f, FontWeight.Bold, colors.ink)
    private val mainTitle = style(17f, 19f, FontWeight.ExtraBold, colors.ink)
    private val kindStyle = style(11f, 13f, FontWeight.Bold, colors.ink).copy(letterSpacing = 0.3.sp)
    private val line = style(11.5f, 14f, FontWeight.Normal, colors.grey)
    private val text = style(12.5f, 15.5f, FontWeight.Normal, colors.ink)

    private fun measure(s: AnnotatedString, style: TextStyle, lines: Int) =
        measurer.measure(s, style, TextOverflow.Ellipsis, maxLines = lines, constraints = Constraints(maxWidth = inner))

    private fun measure(s: String, style: TextStyle, lines: Int) = measure(AnnotatedString(s), style, lines)

    /** Height of the note about programmes left out. */
    private val more by lazy { measure("+", line, 1).size.height + under }

    private fun heading(e: Entry, main: Boolean): AnnotatedString {
        val p = e.programme
        val kind = p.kindOf
        val color = colors.of(kind)
        // News and magazines come in between: less weight.
        val weight = if (kind == Kind.NEWS || kind == Kind.MAGAZINE) FontWeight.Medium else FontWeight.Bold
        return buildAnnotatedString {
            when {
                e.continued -> withStyle(SpanStyle(color = colors.grey, fontWeight = FontWeight.Medium)) {
                    append("… ${p.title}, ${words.until(words.time(p.stop))}")
                }
                main -> {
                    withStyle(SpanStyle(color = colors.ink)) { append(words.time(p.start)) }
                    append(' ')
                    withStyle(SpanStyle(color = color)) { append(p.title) }
                }
                else -> {
                    withStyle(SpanStyle(color = colors.ink, fontWeight = FontWeight.Bold)) { append(words.time(p.start)) }
                    append(' ')
                    withStyle(SpanStyle(color = color, fontWeight = weight)) { append(p.title) }
                }
            }
        }
    }

    /** The second line and the text. */
    private fun belowTitle(p: Programme, main: Boolean): Pair<String, String?> {
        val (parts, text) = p.printed(words.episode)
        return (parts + listOfNotNull(words.until(words.time(p.stop)).takeIf { main })).joinToString(" · ") to text
    }

    private fun kindName(p: Programme) = p.kindOf?.let { words.kinds.getValue(it).uppercase(words.locale) }

    private fun weight(e: Entry, main: Boolean): Long =
        if (main) Long.MAX_VALUE else (e.programme.stop - e.programme.start).coerceAtMost(4 * 3600)

    private fun headHeight(e: Entry, main: Boolean): Int =
        measure(heading(e, main), if (main) mainTitle else title, if (main) 4 else 3).size.height +
            if (main && kindName(e.programme) != null) kindHeight else 0

    private val kindHeight by lazy { measure("X", kindStyle, 1).size.height }
    private val shortHeight by lazy { measure("20.15 X", title, 1).size.height }
    private val textHeight by lazy { measure("X", text, 1).size.height }
    private val lineHeight by lazy { measure("X", line, 1).size.height }

    /** A picture, with the kind above the title (the main programme has it anyway). */
    private fun pictureOf(p: Programme, main: Boolean): Int = when {
        p.image == null -> 0
        main -> mainPictureHeight + under
        else -> pictureHeight + under + if (kindName(p) != null) kindHeight else 0
    }

    /** Enough of an entry to say how high its part is to be; the texts only by their length. */
    private fun rough(e: Entry, main: Boolean) = Block(
        head = headHeight(e, main),
        short = shortHeight,
        line = if (belowTitle(e.programme, main).first.isEmpty()) 0 else lineHeight + small,
        textLines = if (e.continued) 0 else (e.programme.desc?.length ?: 0) / 24,
        textLine = textHeight,
        picture = if (e.continued) 0 else pictureOf(e.programme, main),
        weight = weight(e, main),
        main = main,
        fixed = e.continued,
    )

    private fun split(list: List<Programme>, part: DayPart): Pair<List<Entry>, Entry?> {
        val entries = entries(list, day, part)
        return entries to if (part == DayPart.PRIME) mainOf(entries, day) else null
    }

    /** The heights of the parts for all [channels]; parts in which none has a programme are left out. */
    fun parts(channels: List<List<Programme>>, bar: Int, primeBar: Int): PageParts {
        var y = 0
        // Dozens of channels tell as much as hundreds; the rest only where they have nothing.
        val filled = channels.filter { it.isNotEmpty() }
        val out = DayPart.entries.mapNotNull { part ->
            fun high(some: List<List<Programme>>): Int {
                val columns = some.map { list ->
                    val (entries, main) = split(list, part)
                    entries.map { rough(it, it == main) }
                }
                return partHeight(columns, part == DayPart.PRIME, gap)
            }
            val h = high(filled.take(SAMPLE)).takeIf { it > 0 } ?: high(filled.drop(SAMPLE))
            if (h == 0) return@mapNotNull null
            val b = if (part == DayPart.PRIME) primeBar else bar
            PageParts.Part(part, y, b, h + gap * 2).also { y = it.bottom }
        }
        return PageParts(out)
    }

    /** The column of a channel with [list], as high as [parts] says. */
    fun column(list: List<Programme>, parts: PageParts): Map<DayPart, PlacedPart> =
        parts.parts.associate { it.part to set(list, it) }

    private fun set(list: List<Programme>, part: PageParts.Part): PlacedPart {
        val (entries, main) = split(list, part.part)
        val said = entries.map { e -> if (e.continued) "" to null else belowTitle(e.programme, e == main) }
        val seconds = said.map { (second, _) -> second.takeIf { it.isNotEmpty() }?.let { measure(it, line, 2) } }
        val descriptions = said.map { (_, desc) -> desc?.let { measure(it, text, MAX_LINES) } }
        val blocks = entries.mapIndexed { i, e ->
            Block(
                head = headHeight(e, e == main),
                short = shortHeight,
                line = seconds[i]?.let { it.size.height + small } ?: 0,
                textLines = descriptions[i]?.lineCount ?: 0,
                textLine = textHeight,
                picture = if (e.continued) 0 else pictureOf(e.programme, e == main),
                weight = weight(e, e == main),
                main = e == main,
                fixed = e.continued,
            )
        }
        val shown = fit(blocks, part.height - gap, gap, more)
        var y = gap
        val placed = entries.mapIndexedNotNull { i, e ->
            val s = shown[i]
            if (s.head == Shown.Head.NONE) return@mapIndexedNotNull null
            place(e, e == main, s, seconds[i], descriptions[i], y, s.height(blocks[i])).also { y += it.height + gap }
        }
        return PlacedPart(placed, entries.size - placed.size)
    }

    /** From the top: picture, kind, time and title, second line, description. */
    private fun place(e: Entry, main: Boolean, s: Shown, second: TextLayoutResult?, desc: TextLayoutResult?, top: Int, height: Int): Placed {
        val p = e.programme
        val texts = mutableListOf<Pair<TextLayoutResult, Int>>()
        var y = 0
        fun add(t: TextLayoutResult) {
            texts += t to y
            y += t.size.height
        }
        val picture = if (!s.picture) 0 else if (main) mainPictureHeight else pictureHeight
        if (picture > 0) y += picture + under
        if (main || s.picture) {
            kindName(p)?.let { add(measure(it, kindStyle.copy(color = colors.of(p.kindOf)), 1)) }
        }
        val titleY = y
        val lines = if (s.head == Shown.Head.SHORT) 1 else if (main) 4 else 3
        add(measure(heading(e, main), if (main) mainTitle else title, lines))
        if (s.line && second != null) {
            y += small
            add(second)
        }
        if (s.textLines > 0 && desc != null) {
            add(if (s.textLines == desc.lineCount && !desc.hasVisualOverflow) desc else measure(desc.layoutInput.text, text, s.textLines))
        }
        return Placed(e, top, maxOf(y, height), picture, texts, titleY)
    }

    companion object {
        /** Room at the sides of a column: at the start for the marks of what is on and of recordings. */
        val PAD_START = 9.dp
        val PAD_END = 7.dp
        private const val MAX_LINES = 12
        private const val SAMPLE = 50
    }
}
