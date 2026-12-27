package io.github.hofheinz.prmp.ui.tv

import android.app.Application
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.ChevronLeft
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.VisibilityOff
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledIconToggleButton
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.TeletextInfo
import io.github.hofheinz.prmp.api.TeletextPage
import io.github.hofheinz.prmp.api.TeletextRow
import io.github.hofheinz.prmp.api.TeletextShown
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Teletext pages have 40 columns and 25 rows. */
const val TTX_COLUMNS = 40
const val TTX_ROWS = 25

/** Cell flags, as the player sends them. */
const val TTX_DOUBLE = 1
const val TTX_BELOW = 2
const val TTX_CONCEAL = 8

/** One cell of a page. */
data class TtxCell(val ch: Char, val fg: Int, val bg: Int, val flags: Int)

/** The row's 40 cells (missing ones blank, white on black). */
fun TeletextRow.cells(): List<TtxCell> = List(TTX_COLUMNS) { i ->
    fun hex(s: String, d: Int) = s.getOrNull(i)?.digitToIntOrNull(16) ?: d
    TtxCell(text.getOrNull(i) ?: ' ', hex(fg, 7), hex(bg, 0), hex(flags, 0))
}

/** A block mosaic (U+E200 to U+E27F): its six blocks (bit 0 top left … bit 5 bottom right) and whether separated. */
fun ttxMosaic(ch: Char): Pair<Int, Boolean>? {
    val c = ch.code
    if (c !in 0xE200..0xE27F) return null
    return (c and 0x3F) to (c >= 0xE240)
}

/** The page number (100–899) written at or next to column [col] of [text], if any: a tap there goes to it. */
fun ttxPageAt(text: String, col: Int): Int? {
    var i = 0
    while (i < text.length) {
        if (!text[i].isDigit()) {
            i++
            continue
        }
        val start = i
        while (i < text.length && text[i].isDigit()) i++
        val n = text.substring(start, i).toIntOrNull()
        if (i - start == 3 && n != null && n in 100..899 && col in start - 1..i) return n
    }
    return null
}

/** The teletext colours: black, red, green, yellow, blue, magenta, cyan, white. */
private val TTX_COLOURS = listOf(
    Color(0xFF000000), Color(0xFFFF0000), Color(0xFF00FF00), Color(0xFFFFFF00),
    Color(0xFF0000FF), Color(0xFFFF00FF), Color(0xFF00FFFF), Color(0xFFFFFFFF),
)

private fun ttxColour(c: Int) = TTX_COLOURS[c and 7]

data class TeletextUi(
    val page: Int = 100,
    /** The subpage chosen; null: the newest. */
    val sub: Int? = null,
    val info: TeletextInfo? = null,
    val data: TeletextPage? = null,
    val error: String? = null,
    /** What the TV shows of teletext (any channel's), null: none. */
    val shown: TeletextShown? = null,
) {
    /** This channel's teletext is on the TV: page changes here follow there. */
    val onTv: Boolean get() = shown != null && shown.channel == info?.channel
}

class TeletextViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _state = MutableStateFlow(TeletextUi())
    val state: StateFlow<TeletextUi> = _state.asStateFlow()
    private var channel: Long? = null
    private var started = false
    /** Changed by the user: the first page then is no longer chosen for them. */
    private var moved = false

    /** Open [channel]'s teletext (null: the channel playing) at the page the TV shows, else its first. */
    fun start(channel: Long?) {
        if (started) return
        started = true
        this.channel = channel
        viewModelScope.launch {
            try {
                val info = repo.api!!.teletext(channel)
                this@TeletextViewModel.channel = info.channel
                _state.update { it.copy(info = info, shown = info.shown, error = null) }
                if (!moved) go(info.shown?.takeIf { s -> s.channel == info.channel }?.page ?: info.initialPage, user = false)
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(error = e.message ?: e.toString()) }
            }
        }
    }

    /** Fetch the page shown again (it may have come, or changed), and what the TV shows. */
    fun refresh() {
        val s = _state.value
        viewModelScope.launch {
            try {
                if (started && channel != null) {
                    val info = repo.api!!.teletext(channel)
                    _state.update { it.copy(info = info, shown = info.shown) }
                }
                val p = repo.api!!.teletextPage(s.page, channel, s.sub)
                // Only if still the page asked for.
                _state.update { if (it.page == p.number && it.sub == s.sub) it.copy(data = p, error = null) else it }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(error = e.message ?: e.toString()) }
            }
        }
    }

    fun go(n: Int, user: Boolean = true) {
        if (n !in 100..899) return
        if (user) moved = true
        _state.update { it.copy(page = n, sub = null, data = it.data?.takeIf { d -> d.number == n }) }
        refresh()
        if (user) followOnTv()
    }

    /** The page after or before the one shown that there is. */
    fun step(up: Boolean) {
        val from = _state.value.page
        moved = true
        viewModelScope.launch {
            val next = try {
                repo.api!!.teletextStep(from, up, channel).page
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                null
            }
            go(next ?: if (up) (from + 1).coerceAtMost(899) else (from - 1).coerceAtLeast(100))
        }
    }

    /** The next or previous subpage. */
    fun subpage(delta: Int) {
        val s = _state.value
        val subs = s.data?.subpages.orEmpty()
        if (subs.isEmpty()) return
        val at = subs.indexOf(s.sub ?: s.data?.sub ?: subs.first()).coerceAtLeast(0)
        val next = subs[(at + delta).mod(subs.size)]
        _state.update { it.copy(sub = next) }
        refresh()
        followOnTv()
    }

    /** A colour key: the page's link; without links red and green step back and forward. */
    fun colour(i: Int) {
        val link = _state.value.data?.links?.getOrNull(i)
        when {
            link != null -> go(link)
            i == 0 -> step(up = false)
            i == 1 -> step(up = true)
        }
    }

    /** Show the page on the TV, or take teletext off it if this channel's is there. */
    fun toggleTv() {
        val s = _state.value
        viewModelScope.launch {
            try {
                val r = if (s.onTv) repo.api!!.teletextHide() else repo.api!!.teletextShow(s.page, s.sub, s.shown?.mode == "mix")
                _state.update { it.copy(shown = r.shown) }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(error = e.message ?: e.toString()) }
            }
        }
    }

    /** While this channel's teletext is on the TV, the TV shows the page chosen here. */
    private fun followOnTv() {
        val s = _state.value
        if (!s.onTv) return
        viewModelScope.launch {
            try {
                val r = repo.api!!.teletextShow(s.page, s.sub, s.shown?.mode == "mix")
                _state.update { it.copy(shown = r.shown) }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
            }
        }
    }
}

/** Teletext of the channel playing ([channel] 0) or of [channel]. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TeletextScreen(channel: Long, onBack: () -> Unit) {
    val vm: TeletextViewModel = viewModel()
    LaunchedEffect(channel) { vm.start(channel.takeIf { it > 0 }) }
    val st by vm.state.collectAsStateWithLifecycle()
    var reveal by rememberSaveable { mutableStateOf(false) }
    // Fetched again every 2 s while shown: pages come as they are broadcast.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(st.page, st.sub) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                vm.refresh()
                delay(2000)
            }
        }
    }
    val page = st.data
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(listOfNotNull(stringResource(R.string.ttx_title), st.info?.name?.takeIf { it.isNotEmpty() }).joinToString(" · ")) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("teletext")
                IconButton(onClick = { reveal = !reveal }) {
                    Icon(
                        if (reveal) Icons.Filled.VisibilityOff else Icons.Filled.Visibility,
                        stringResource(if (reveal) R.string.ttx_conceal else R.string.ttx_reveal),
                    )
                }
                // Highlighted while this channel's teletext is on the TV; a tap takes it off.
                FilledIconToggleButton(checked = st.onTv, onCheckedChange = { vm.toggleTv() }) {
                    Icon(Icons.Filled.Tv, stringResource(if (st.onTv) R.string.ttx_hide_from_tv else R.string.ttx_show_on_tv))
                }
            },
        )
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            val rows = page?.rows.orEmpty()
            TeletextCanvas(
                rows,
                reveal,
                Modifier.widthIn(max = 720.dp).fillMaxWidth().aspectRatio(TTX_COLUMNS * 0.8f / TTX_ROWS),
                description = rows.joinToString("\n") { it.text.trimEnd() },
            ) { r, c -> rows.getOrNull(r)?.let { ttxPageAt(it.text, c) }?.let(vm::go) }
            val waiting = when {
                st.error != null -> st.error
                page == null -> stringResource(R.string.ttx_loading)
                page.found -> null
                page.state == "starting" -> stringResource(R.string.ttx_starting)
                page.state == "no_teletext" -> stringResource(R.string.ttx_none)
                page.state == "ended" -> stringResource(R.string.ttx_ended, page.message.orEmpty())
                page.next != null -> stringResource(R.string.ttx_missing, page.number, page.next)
                else -> stringResource(R.string.ttx_looking, page.number)
            }
            waiting?.let { Text(it, color = if (st.error != null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant) }
            PageControls(st, vm)
            ColourKeys(page, vm)
            st.info?.let { i ->
                Text(
                    stringResource(if (i.source == "web") R.string.ttx_from_web else R.string.ttx_from_stream),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Spacer(Modifier.size(16.dp))
        }
    }
}

/** Previous and next page, the page number to type, and the subpages. */
@Composable
private fun PageControls(st: TeletextUi, vm: TeletextViewModel) {
    var typed by remember(st.page) { mutableStateOf(st.page.toString()) }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        IconButton(onClick = { vm.step(up = false) }) { Icon(Icons.Filled.ChevronLeft, stringResource(R.string.ttx_previous_page)) }
        OutlinedTextField(
            value = typed,
            onValueChange = { v ->
                val digits = v.filter(Char::isDigit).take(3)
                typed = digits
                if (digits.length == 3) digits.toIntOrNull()?.let(vm::go)
            },
            label = { Text(stringResource(R.string.ttx_page)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Go),
            keyboardActions = KeyboardActions(onGo = { typed.toIntOrNull()?.let(vm::go) }),
            modifier = Modifier.width(112.dp),
        )
        IconButton(onClick = { vm.step(up = true) }) { Icon(Icons.Filled.ChevronRight, stringResource(R.string.ttx_next_page)) }
    }
    val subs = st.data?.subpages.orEmpty()
    if (subs.size > 1) {
        val at = st.sub ?: st.data?.sub ?: subs.first()
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { vm.subpage(-1) }) { Icon(Icons.Filled.ChevronLeft, stringResource(R.string.ttx_previous_subpage)) }
            Text(stringResource(R.string.ttx_subpage, at, subs.size))
            IconButton(onClick = { vm.subpage(1) }) { Icon(Icons.Filled.ChevronRight, stringResource(R.string.ttx_next_subpage)) }
        }
    }
}

/** The four colour keys: the page's links (red and green also without). */
@Composable
private fun ColourKeys(page: TeletextPage?, vm: TeletextViewModel) {
    val names = listOf(R.string.ttx_red, R.string.ttx_green, R.string.ttx_yellow, R.string.ttx_blue)
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (i in 0..3) {
            val link = page?.links?.getOrNull(i)
            val colour = TTX_COLOURS[listOf(1, 2, 3, 4)[i]]
            val label = stringResource(names[i])
            FilledTonalButton(
                onClick = { vm.colour(i) },
                enabled = link != null || i < 2,
                colors = ButtonDefaults.filledTonalButtonColors(containerColor = colour, contentColor = if (i == 3) Color.White else Color.Black),
                modifier = Modifier.semantics { contentDescription = link?.let { "$label: $it" } ?: label },
            ) { Text(link?.toString() ?: " ") }
        }
    }
}

/**
 * A page drawn as the TV shows it: backgrounds, characters in a monospaced
 * font fitted to the cells, block mosaics as rectangles. A tap on a page
 * number calls [onTap] with the cell.
 */
@Composable
fun TeletextCanvas(
    rows: List<TeletextRow>,
    reveal: Boolean,
    modifier: Modifier,
    description: String = "",
    onTap: (row: Int, col: Int) -> Unit,
) {
    val measurer = rememberTextMeasurer()
    val density = LocalDensity.current
    val cells = remember(rows) { rows.map { it.cells() } }
    Box(
        modifier
            .semantics { contentDescription = description }
            .pointerInput(rows) {
                detectTapGestures { o ->
                    onTap((o.y / (size.height / TTX_ROWS.toFloat())).toInt(), (o.x / (size.width / TTX_COLUMNS.toFloat())).toInt())
                }
            }
            .drawWithCache {
                val cw = size.width / TTX_COLUMNS
                val rh = size.height / TTX_ROWS
                // A monospaced font whose glyphs fill the cells' height;
                // spacing makes each advance exactly one cell.
                val em = minOf(cw / 0.6f, rh * 0.92f)
                val base = TextStyle(fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Bold, fontSize = with(density) { em.toSp() })
                val advance = measurer.measure(AnnotatedString("0".repeat(10)), base).size.width / 10f
                val style = base.copy(letterSpacing = with(density) { (cw - advance).toSp() })
                fun line(row: List<TtxCell>, double: Boolean): AnnotatedString? {
                    var any = false
                    val s = buildAnnotatedString {
                        for (c in row) {
                            val shown = c.flags and TTX_BELOW == 0 && (c.flags and TTX_DOUBLE != 0) == double &&
                                ttxMosaic(c.ch) == null && (reveal || c.flags and TTX_CONCEAL == 0)
                            if (shown && c.ch != ' ') any = true
                            withStyle(SpanStyle(color = ttxColour(c.fg))) { append(if (shown) c.ch else ' ') }
                        }
                    }
                    return s.takeIf { any }
                }
                val layouts = cells.map { row ->
                    listOf(false, true).map { d -> line(row, d)?.let { measurer.measure(it, style, softWrap = false, maxLines = 1) } }
                }
                onDrawBehind {
                    drawRect(Color.Black)
                    cells.forEachIndexed { r, row ->
                        val y = r * rh
                        row.forEachIndexed { c, cell ->
                            if (cell.bg != 0) drawRect(ttxColour(cell.bg), Offset(c * cw, y), Size(cw + 0.5f, rh + 0.5f))
                        }
                        row.forEachIndexed { c, cell ->
                            val m = ttxMosaic(cell.ch) ?: return@forEachIndexed
                            if (cell.flags and TTX_BELOW != 0 || (!reveal && cell.flags and TTX_CONCEAL != 0)) return@forEachIndexed
                            val h = if (cell.flags and TTX_DOUBLE != 0) 2 * rh else rh
                            val gap = if (m.second) cw * 0.1f else 0f
                            for (bit in 0..5) {
                                if (m.first and (1 shl bit) == 0) continue
                                val x0 = c * cw + (bit % 2) * cw / 2 + gap
                                val y0 = y + (bit / 2) * h / 3 + gap
                                drawRect(ttxColour(cell.fg), Offset(x0, y0), Size(cw / 2 - gap + 0.5f, h / 3 - gap + 0.5f))
                            }
                        }
                        val (normal, double) = layouts.getOrNull(r) ?: return@forEachIndexed
                        normal?.let { drawText(it, topLeft = Offset(0f, y + (rh - it.size.height) / 2)) }
                        double?.let {
                            scale(1f, 2f, pivot = Offset(0f, y)) { drawText(it, topLeft = Offset(0f, y + (rh - it.size.height) / 2)) }
                        }
                    }
                }
            },
    )
}
