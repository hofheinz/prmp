package io.github.hofheinz.prmp.ui.pages

import android.app.Application
import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.rememberTransformableState
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Construction
import androidx.compose.material.icons.filled.Dashboard
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.LocalGasStation
import androidx.compose.material.icons.filled.SportsSoccer
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material.icons.filled.WbSunny
import androidx.compose.material3.Button
import androidx.compose.material3.FilledIconToggleButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.InfoItem
import io.github.hofheinz.prmp.api.InfoSettings
import io.github.hofheinz.prmp.api.InfoViews
import io.github.hofheinz.prmp.api.Overlay
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.detailsLanguage
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceChips
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.KeptBox
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Menu
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.TransportSizes
import io.github.hofheinz.prmp.ui.components.rememberMenu
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What kinds of items there are, in the order they are offered. */
internal val INFO_KINDS = listOf("weather", "football", "fuel", "traffic")

internal fun infoIcon(kind: String): ImageVector = when (kind) {
    "weather" -> Icons.Filled.WbSunny
    "football" -> Icons.Filled.SportsSoccer
    "fuel" -> Icons.Filled.LocalGasStation
    "traffic" -> Icons.Filled.Construction
    else -> Icons.Filled.Dashboard
}

internal fun infoLabel(kind: String): Int = when (kind) {
    "weather" -> R.string.pages_weather
    "football" -> R.string.pages_football
    "fuel" -> R.string.pages_fuel
    "traffic" -> R.string.pages_traffic
    else -> R.string.pages_title
}

/** A page's name, or its number if it has none. */
@Composable
internal fun infoPageName(s: InfoSettings?, page: Int): String =
    s?.pages?.getOrNull(page)?.name?.ifEmpty { null } ?: stringResource(R.string.pages_page_number, page + 1)

// ---- the pages in the app ----

/** A place in the information pages: page [page], and the [item] of it in full (null: all of them) with its [view] and [step], from 0. */
internal data class InfoPlace(val page: Int = 0, val item: Int? = null, val view: Int = 0, val step: Int = 0)

/** Where the TV is ([PlayerStatus.infoPage]). */
private fun Overlay.place() = InfoPlace(page, item, view, step)

/** The page shown in the app: [at], its picture and the item's views; [error] if it could not be loaded. */
internal data class InfoUi(
    val at: InfoPlace = InfoPlace(),
    val picture: ImageBitmap? = null,
    val views: InfoViews? = null,
    val loading: Boolean = false,
    val error: String? = null,
)

/**
 * The information pages as pictures drawn by the player. While a page is on
 * the TV, both show the same: a tap here moves the page there, a key of the
 * remote control the one here.
 */
internal class InfoPagesViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _state = MutableStateFlow(InfoUi())
    val state: StateFlow<InfoUi> = _state.asStateFlow()
    private var load: Job? = null
    /** Moves on their way to the player: what it reports meanwhile is older. */
    private var moving = 0

    /** Load the picture of what is shown now (the one before stays until it is there). */
    fun refresh() {
        val at = _state.value.at
        load?.cancel()
        load = viewModelScope.launch {
            _state.update { it.copy(loading = true) }
            try {
                val api = repo.api ?: return@launch
                val lang = detailsLanguage()
                val views = api.infoViews(at.page, at.item, lang)
                val view = if (at.item == null) null else at.view.coerceIn(0, (views.views.size - 1).coerceAtLeast(0))
                val png = api.infoImage(at.page, at.item, view, at.step, lang, 1920)
                val picture = withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(png, 0, png.size)?.asImageBitmap() }
                _state.update { if (it.at == at) it.copy(picture = picture, views = views, error = null) else it }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(error = repo.why(e)) }
            } finally {
                if (_state.value.at == at) _state.update { it.copy(loading = false) }
            }
        }
    }

    /** Go to [at]; the TV follows if a page is [onTv]. */
    fun go(at: InfoPlace, onTv: Boolean) {
        if (at == _state.value.at) return
        _state.update { it.copy(at = at, views = it.views.takeIf { _ -> it.at.page == at.page && it.at.item == at.item }) }
        if (!onTv) return
        viewModelScope.launch {
            moving++
            try {
                repo.exec { showInfoPage(at.page, at.item, at.view.takeIf { at.item != null }, at.step) }
            } finally {
                moving--
            }
        }
    }

    /** The page on the TV was moved (by the remote control or another device). */
    fun follow(shown: InfoPlace) {
        if (moving == 0) go(shown, onTv = false)
    }

    /** Put the page on the TV, or take it off. */
    fun toggleTv(onTv: Boolean) {
        val at = _state.value.at
        if (onTv) repo.command { closeOverlay() }
        else repo.startCommand { force -> showInfoPage(at.page, at.item, at.view.takeIf { at.item != null }, at.step, force) }
    }
}

/** The information pages in the app, starting with [page]; [onEdit] opens their setup. */
@Composable
fun InfoPagesScreen(page: Int, onBack: () -> Unit, onEdit: () -> Unit) {
    val vm: InfoPagesViewModel = viewModel()
    val st by vm.state.collectAsStateWithLifecycle()
    val settings by vm.repo.info.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val server by vm.repo.server.collectAsStateWithLifecycle()
    val shown = snap?.status?.infoPage?.place()
    val admin = server?.role == "admin"
    val pages = settings?.pages.orEmpty()
    val at = st.at
    val item = at.item?.let { pages.getOrNull(at.page)?.items?.getOrNull(it) }
    val start = { n: Int -> opened(n, pages.getOrNull(n)?.items.orEmpty()) }

    // Where it begins: with the page asked for, unless the TV shows one.
    LaunchedEffect(settings != null) {
        if (settings != null && st.picture == null && shown == null) vm.go(start(page), onTv = false)
    }
    LaunchedEffect(shown) { shown?.let(vm::follow) }
    // The page went (removed in the setup).
    LaunchedEffect(pages.size) { if (pages.isNotEmpty() && at.page >= pages.size) vm.go(start(0), onTv = false) }
    // Drawn again every minute (the clock, new data).
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(at, settings) {
        if (pages.getOrNull(at.page)?.items.isNullOrEmpty()) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                vm.refresh()
                delay(60_000)
            }
        }
    }
    // From an item in full back to its page, if there is more on it.
    val overview = { vm.go(InfoPlace(at.page), shown != null) }
    val inFull = at.item != null && pages.getOrNull(at.page)?.items.orEmpty().size > 1
    BackHandler(enabled = inFull) { overview() }

    Column(Modifier.fillMaxSize()) {
        AppBar(item?.let { stringResource(infoLabel(it.kind)) } ?: stringResource(R.string.pages_title), { if (inFull) overview() else onBack() }, help = "info-pages") {
            if (admin && pages.isNotEmpty()) {
                IconButton(onClick = onEdit) { Icon(Icons.Filled.Edit, stringResource(R.string.pages_edit)) }
            }
            if (pages.isNotEmpty()) {
                // Highlighted while a page is on the TV; a tap takes it off.
                FilledIconToggleButton(checked = shown != null, onCheckedChange = { vm.toggleTv(shown != null) }) {
                    Icon(Icons.Filled.Tv, stringResource(if (shown != null) R.string.pages_hide_from_tv else R.string.pages_show_on_tv))
                }
            }
        }
        Box(Modifier.fillMaxWidth().height(2.dp)) { if (st.loading) LinearProgressIndicator(Modifier.fillMaxSize()) }
        KeptBox(settings, vm.repo::refreshInfo) { s ->
            if (s.pages.all { it.items.isEmpty() }) {
                EmptyText(stringResource(if (admin) R.string.pages_none_text else R.string.pages_none_admin)) {
                    if (admin) Button(onClick = onEdit) { Text(stringResource(R.string.pages_edit)) }
                }
            } else {
                PageView(vm, st, s, shown != null)
            }
        }
    }
}

/** The page shown ([InfoUi.at]) with what leads to the others; the TV follows if a page is [onTv]. */
@Composable
private fun PageView(vm: InfoPagesViewModel, st: InfoUi, s: InfoSettings, onTv: Boolean) {
    val pages = s.pages
    val at = st.at
    val items = pages.getOrNull(at.page)?.items.orEmpty()
    fun go(to: InfoPlace) = vm.go(to, onTv)
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (pages.size > 1) {
            ChoiceChips(pages.indices.toList(), at.page, { infoPageName(s, it) }) { go(opened(it, pages[it].items)) }
        }
        val views = st.views
        if (at.item != null && views != null && views.views.size > 1) {
            ChoiceChips(views.views.indices.toList(), views.view.takeIf { at.view !in views.views.indices } ?: at.view, { views.views[it] }) {
                go(at.copy(view = it, step = 0))
            }
        }
        if (items.isEmpty()) {
            EmptyText(stringResource(R.string.pages_page_empty))
            return@Column
        }
        PagePicture(st, items) { i -> go(InfoPlace(at.page, i, firstView(items[i]))) }
        val steps = views?.steps?.getOrNull(at.view) ?: 1
        if (at.item != null && steps > 1) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(enabled = at.step > 0, onClick = { go(at.copy(step = at.step - 1)) }) {
                    Icon(Icons.Filled.KeyboardArrowUp, stringResource(R.string.pages_step_back))
                }
                Text(stringResource(R.string.pages_step, at.step + 1, steps), style = MaterialTheme.typography.labelLarge)
                IconButton(enabled = at.step < steps - 1, onClick = { go(at.copy(step = at.step + 1)) }) {
                    Icon(Icons.Filled.KeyboardArrowDown, stringResource(R.string.pages_step_forward))
                }
            }
        }
        st.error?.let { LoadError(it, vm::refresh) }
        Hint(
            stringResource(
                when {
                    onTv -> R.string.pages_hint_tv
                    at.item == null -> R.string.pages_hint
                    else -> R.string.pages_hint_zoom
                },
            ),
        )
        Spacer(Modifier.height(16.dp))
    }
}

/** The view an item opens with (as on the TV): the chosen fuel's prices, else the first. */
internal fun firstView(i: InfoItem): Int = if (i.kind == "fuel") FUELS.indexOf(i.fuel).coerceAtLeast(0) else 0

/** How page [page] with [items] opens: a single item in full, as on the TV. */
internal fun opened(page: Int, items: List<InfoItem>): InfoPlace = when (items.size) {
    1 -> InfoPlace(page, 0, firstView(items[0]))
    else -> InfoPlace(page)
}

/** The page's picture: two fingers enlarge it, a tap on an item opens it ([onItem], on the overview). */
@Composable
private fun PagePicture(st: InfoUi, items: List<InfoItem>, onItem: (Int) -> Unit) {
    var scale by remember(st.at) { mutableFloatStateOf(1f) }
    var offset by remember(st.at) { mutableStateOf(Offset.Zero) }
    // Not higher than the screen (a phone held sideways).
    val high = with(LocalDensity.current) { LocalWindowInfo.current.containerSize.height.toDp() } - 120.dp
    BoxWithConstraints(Modifier.widthIn(max = (high * 16 / 9).coerceIn(320.dp, 1280.dp)).fillMaxWidth().aspectRatio(16f / 9f).clip(RoundedCornerShape(12.dp))) {
        val w = constraints.maxWidth.toFloat()
        val h = constraints.maxHeight.toFloat()
        val width = maxWidth
        val height = maxHeight
        val zoom = rememberTransformableState { change, pan, _ ->
            scale = (scale * change).coerceIn(1f, 5f)
            val x = w * (scale - 1) / 2
            val y = h * (scale - 1) / 2
            offset = Offset((offset.x + pan.x).coerceIn(-x, x), (offset.y + pan.y).coerceIn(-y, y))
        }
        Surface(color = Color(0xFF0B0F1A), modifier = Modifier.fillMaxSize()) {}
        Box(
            Modifier.fillMaxSize()
                .transformable(zoom, canPan = { scale > 1f })
                .graphicsLayer { scaleX = scale; scaleY = scale; translationX = offset.x; translationY = offset.y },
        ) {
            st.picture?.let {
                Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit, alpha = if (st.views == null) 0.5f else 1f)
            }
            if (st.at.item == null) {
                st.views?.tiles?.forEachIndexed { i, t ->
                    val item = items.getOrNull(i)
                    if (t.size == 4 && item != null) {
                        val open = stringResource(infoLabel(item.kind)) + ": " + infoSummary(item)
                        Box(
                            Modifier.offset(width * t[0], height * t[1]).size(width * t[2], height * t[3])
                                .clip(RoundedCornerShape(8.dp))
                                .clickable(role = Role.Button) { onItem(i) }
                                .semantics { contentDescription = open },
                        )
                    }
                }
            }
        }
    }
}

/** An item in a few words: "Kassel · 7 days, rain radar". */
@Composable
internal fun infoSummary(i: InfoItem): String {
    val place = i.place?.name.orEmpty()
    val km = i.km?.let { stringResource(R.string.pages_km, it.toInt()) }
    val extras = when (i.kind) {
        "weather" -> listOfNotNull(
            i.days?.let { pluralStringResource(R.plurals.pages_days, it, it) },
            stringResource(R.string.pages_radar).takeIf { i.radar != false },
            stringResource(R.string.pages_warnings).takeIf { i.warnings != false },
        )
        "football" -> listOfNotNull(stringResource(R.string.pages_table).takeIf { i.table != false })
        "fuel" -> listOf(stringResource(fuelLabel(i.fuel)))
        "traffic" -> listOfNotNull(
            stringResource(R.string.pages_closures),
            stringResource(R.string.pages_works).takeIf { i.works != false },
            stringResource(R.string.pages_reports).takeIf { i.reports != false },
        )
        else -> emptyList()
    }
    val first = if (i.kind == "football") i.leagues.orEmpty().joinToString(", ") { it.name } else listOfNotNull(place, km).joinToString(", ")
    val teams = i.teams.orEmpty().takeIf { it.isNotEmpty() }?.let { stringResource(R.string.pages_teams_first, it.joinToString(", ")) }
    return listOfNotNull(first, extras.joinToString(", "), teams).filter { it.isNotEmpty() }.joinToString(" · ")
}

/** The kinds of fuel, in the order of their views. */
internal val FUELS = listOf("e5", "e10", "diesel")

internal fun fuelLabel(f: String?): Int = when (f) {
    "e10" -> R.string.pages_fuel_e10
    "diesel" -> R.string.pages_fuel_diesel
    else -> R.string.pages_fuel_e5
}

// ---- "Now playing" ----

/** How wide [InfoPageButton] is at sizes [z]; null while no page is set up. */
fun infoPageWidth(info: InfoSettings?, z: TransportSizes): Dp? = z.other.takeIf { info?.pages.orEmpty().any { it.items.isNotEmpty() } }

/**
 * Shows an information page on the TV (with several, a menu asks which),
 * or takes the one there off. A long press opens the pages in the app.
 */
@Composable
fun InfoPageButton(s: PlayerStatus, info: InfoSettings?, z: TransportSizes) {
    val repo = LocalContext.current.app.repository
    val nav = LocalNavigator.current
    val menu = rememberMenu()
    val pages = info?.pages.orEmpty().withIndex().filter { it.value.items.isNotEmpty() }
    val on = s.infoPage != null
    fun show(page: Int) = repo.startCommand { force -> showInfoPage(page, force = force) }
    Box {
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier.size(z.other).clip(CircleShape).combinedClickable(
                role = Role.Button,
                onLongClickLabel = stringResource(R.string.pages_view_here),
                onLongClick = { nav.infoPages(s.infoPage?.page ?: 0) },
                onClick = {
                    when {
                        on -> repo.command { closeOverlay() }
                        pages.size == 1 -> show(pages[0].index)
                        else -> menu.show()
                    }
                },
            ),
        ) {
            Icon(
                Icons.Filled.Dashboard,
                stringResource(if (on) R.string.pages_hide_from_tv else R.string.pages_show_on_tv),
                Modifier.size(z.otherIcon),
                tint = if (on) MaterialTheme.colorScheme.primary else LocalContentColor.current,
            )
        }
        Menu(menu) {
            for ((i, _) in pages) MenuItem(infoPageName(info, i), Icons.Filled.Tv) { show(i) }
            HorizontalDivider()
            MenuItem(R.string.pages_view_here, Icons.Filled.Dashboard) { nav.infoPages(0) }
        }
    }
}
