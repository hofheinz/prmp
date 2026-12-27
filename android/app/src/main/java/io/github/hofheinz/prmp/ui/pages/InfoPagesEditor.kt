package io.github.hofheinz.prmp.ui.pages

import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.SettingsRemote
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.InfoFound
import io.github.hofheinz.prmp.api.InfoItem
import io.github.hofheinz.prmp.api.InfoLeague
import io.github.hofheinz.prmp.api.InfoPage
import io.github.hofheinz.prmp.api.InfoPlace
import io.github.hofheinz.prmp.api.InfoSettings
import io.github.hofheinz.prmp.api.NamedText
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.Lookup
import io.github.hofheinz.prmp.data.detailsLanguage
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.CheckRow
import io.github.hofheinz.prmp.ui.components.ChoiceChips
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.KeptBox
import io.github.hofheinz.prmp.ui.components.LiveSlider
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.Menu
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MoveItems
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.QueryField
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.label
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rememberReordering
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.components.searchWords
import io.github.hofheinz.prmp.ui.openUrl
import io.github.hofheinz.prmp.ui.plural
import io.github.hofheinz.prmp.ui.settings.KeyDialog
import io.github.hofheinz.prmp.ui.settings.LearnKeyDialog
import io.github.hofheinz.prmp.ui.settings.USUAL
import io.github.hofheinz.prmp.ui.settings.actionName
import io.github.hofheinz.prmp.ui.settings.actionValue
import kotlin.math.roundToInt
import kotlinx.coroutines.launch

/** Minutes after which a page closes by itself; 0: it stays. */
private val CLOSE_AFTER = listOf(1, 2, 5, 10, 20, 30, 60, 0)

/** How many leagues an item can have. */
private const val MAX_LEAGUES = 8

/** How many favourite teams an item can have. */
private const val MAX_TEAMS = 20
private const val FUEL_KEY_PAGE = "https://creativecommons.tankerkoenig.de/"

// ---- changes (pure, tested) ----

/** [this] with entry [from] taken to place [to]. */
internal fun <T> List<T>.moved(from: Int, to: Int): List<T> {
    if (from !in indices || to !in indices) return this
    return toMutableList().apply { add(to, removeAt(from)) }
}

/** [this] with [f] done to entry [i]. */
private fun <T> List<T>.with(i: Int, f: (T) -> T): List<T> = mapIndexed { j, it -> if (j == i) f(it) else it }

/** An entry of a list without names of their own: [key] tells it from the others wherever it stands. */
internal data class Keyed<T>(val key: String, val value: T)

internal fun <T : Any> List<T>.keyed(): List<Keyed<T>> {
    val seen = mutableMapOf<T, Int>()
    return map { Keyed("${seen.merge(it, 1, Int::plus)} $it", it) }
}

/**
 * The keys of the remote control to assign anew once the pages are in a
 * new [order] (the old numbers of the pages, from 0, as they are now): each
 * key goes on opening its page; those of a removed one do again what they
 * always did.
 */
internal fun keysAfter(assigned: Map<String, String>, order: List<Int>): Map<String, String> = buildMap {
    for ((key, action) in assigned) {
        val old = infoPageOf(action) ?: continue
        val new = order.indexOf(old)
        if (new != old) put(key, if (new < 0) USUAL else infoAction(new))
    }
}

/** The action that shows information page [page] (from 0). */
internal fun infoAction(page: Int): String = if (page == 0) "info_page" else "info_page:${page + 1}"

/** The page (from 0) that [action] shows, if it shows one by its number. */
internal fun infoPageOf(action: String): Int? = when {
    actionName(action) != "info_page" -> null
    else -> (actionValue(action) ?: "1").toIntOrNull()?.let { it - 1 }
}

/** A new item of [kind], at [place] if it needs one. */
internal fun newItem(kind: String, place: InfoPlace?): InfoItem = when (kind) {
    "weather" -> InfoItem(kind, place, days = 7, hours = 48, radar = true, warnings = true)
    "fuel" -> InfoItem(kind, place, km = 5.0, fuel = "e5")
    "traffic" -> InfoItem(kind, place, km = 30.0, works = true, reports = true)
    else -> InfoItem(kind, leagues = listOf(InfoLeague("bl1", "1. Bundesliga"), InfoLeague("bl2", "2. Bundesliga")), table = true)
}

// ---- the setup ----

/** Among the keys to choose from: press one on the remote control instead. */
private const val LEARN = "?"

/** Keys that do too much else to be offered for a page. */
private val KEPT_KEYS = setOf("up", "down", "left", "right", "select", "back")

/** What is being edited: item [item] of page [page], or (null) a new one. */
private data class Editing(val page: Int, val item: Int?, val value: InfoItem)

/**
 * Set the information pages up: their items, the keys that open them, the
 * fuel prices' key. Saved at once. [onView] shows the pages themselves.
 */
@Composable
fun InfoPagesEditor(onBack: () -> Unit, onView: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    val settings by repo.info.collectAsStateWithLifecycle()
    val pages = settings?.pages.orEmpty()
    var adding by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) { repo.refreshKeys() }

    // Changes the pages; [order]: where they come from, if they moved (their old numbers).
    suspend fun change(order: List<Int>? = null, f: (List<InfoPage>) -> List<InfoPage>): Boolean {
        val old = repo.info.value?.pages ?: return false
        if (!repo.changeInfo { setInfo(pages = f(old)) }) return false
        val assigned = repo.keys.value?.assigned.orEmpty().associate { it.key to it.action }
        val keys = order?.let { keysAfter(assigned, it) }.orEmpty()
        if (keys.isNotEmpty()) repo.changeKeys(keys)
        return true
    }

    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.pages_edit), onBack, help = "info-pages") {
            if (pages.any { it.items.isNotEmpty() }) {
                IconButton(onClick = onView) { Icon(Icons.Filled.Visibility, stringResource(R.string.pages_view_here)) }
            }
            if (pages.size < (settings?.maxPages ?: 0)) {
                IconButton(onClick = { adding = true }) { Icon(Icons.Filled.Add, stringResource(R.string.pages_add_page)) }
            }
        }
        KeptBox(settings, repo::refreshInfo) { s -> Pages(s, ::change) { adding = true } }
    }
    if (adding) {
        NameDialog(
            stringResource(R.string.pages_add_page),
            if (pages.isEmpty()) stringResource(R.string.pages_page_home) else "",
            stringResource(R.string.pages_page_name),
            max = 40,
            // Without a name it goes by its number.
            valid = { true },
            onDismiss = { adding = false },
        ) { name -> scope.launch { change { it + InfoPage(name, emptyList()) } } }
    }
}

/** The pages of [s] with their items, and what holds for all of them. */
@Composable
private fun Pages(s: InfoSettings, change: suspend (order: List<Int>?, (List<InfoPage>) -> List<InfoPage>) -> Boolean, onAdd: () -> Unit) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val scope = rememberCoroutineScope()
    val snap by repo.status.collectAsStateWithLifecycle()
    val remote by repo.keys.collectAsStateWithLifecycle()
    var editing by remember { mutableStateOf<Editing?>(null) }
    var renaming by rememberSaveable { mutableStateOf<Int?>(null) }
    var deleting by rememberSaveable { mutableStateOf<Int?>(null) }
    var keyFor by rememberSaveable { mutableStateOf<Int?>(null) }
    var fuelKey by rememberSaveable { mutableStateOf(false) }
    val pages = s.pages

    suspend fun items(page: Int, f: (List<InfoItem>) -> List<InfoItem>) = change(null) { all -> all.with(page) { it.copy(items = f(it.items)) } }
    fun add(page: Int, kind: String) {
        // The place most likely meant: one there is already.
        val place = (pages[page].items + pages.flatMap { it.items }).firstNotNullOfOrNull { it.place }
        editing = Editing(page, null, newItem(kind, place))
    }
    fun edit(page: Int, e: Keyed<InfoItem>) {
        val i = pages[page].items.keyed().indexOf(e)
        if (i >= 0) editing = Editing(page, i, e.value)
    }
    fun remove(page: Int, e: Keyed<InfoItem>) = scope.launch {
        val i = pages[page].items.keyed().indexOf(e)
        if (i < 0 || !items(page) { it.filterIndexed { j, _ -> j != i } }) return@launch
        repo.removed(repo.text(R.string.msg_removed, repo.text(infoLabel(e.value.kind)))) {
            setInfo(pages = repo.info.value?.pages.orEmpty().with(page) { it.copy(items = it.items.toMutableList().apply { add(i.coerceAtMost(size), e.value) }) })
        }
    }

    val list = rememberLazyListState()
    val order = rememberReordering(pages.keyed(), { it.key }, list) { p, to ->
        val from = pages.keyed().indexOf(p)
        change(pages.indices.toList().moved(from, to)) { it.moved(from, to) }
    }
    val parts = pages.mapIndexed { i, p ->
        key(i) {
            rememberReordering(p.items.keyed(), { "$i ${it.key}" }, list) { item, to ->
                items(i) { all -> all.moved(all.keyed().indexOf(item), to) }
            }
        }
    }
    ContentColumn {
        LazyColumn(Modifier.fillMaxSize(), state = list) {
            item { Hint(stringResource(R.string.pages_edit_text)) }
            if (pages.isEmpty()) {
                item {
                    EmptyText(stringResource(R.string.pages_none_text)) {
                        Button(onClick = onAdd) { Text(stringResource(R.string.pages_add_page)) }
                    }
                }
            }
            pages.forEachIndexed { i, p ->
                val kinds: @Composable () -> Unit = { for (k in INFO_KINDS) MenuItem(infoLabel(k), infoIcon(k)) { add(i, k) } }
                item {
                    PageHeader(infoPageName(s, i), kinds.takeIf { p.items.size < s.maxItems }) {
                        MenuItem(R.string.action_rename, Icons.Filled.Edit) { renaming = i }
                        order.items.getOrNull(i)?.let { MoveItems(order, it) }
                        MenuItem(R.string.action_delete, Icons.Filled.Delete) { deleting = i }
                    }
                }
                if (p.items.isEmpty()) item { EmptyPage(kinds) }
                val r = parts[i]
                items(r.items, key = r.key, contentType = { "part$i" }) { e ->
                    val menu = rememberMenu()
                    ListItem(
                        leadingContent = { Icon(infoIcon(e.value.kind), null) },
                        headlineContent = { Text(stringResource(infoLabel(e.value.kind))) },
                        supportingContent = { Text(infoSummary(e.value)) },
                        trailingContent = {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                MoreMenu(menu) {
                                    MenuItem(R.string.action_edit, Icons.Filled.Edit) { edit(i, e) }
                                    MoveItems(r, e)
                                    MenuItem(R.string.action_remove, Icons.Filled.Delete) { remove(i, e) }
                                }
                                DragHandle(r, e)
                            }
                        },
                        modifier = reorderableItem(r.state, r.key(e), longPress = false).combinedClickable(onLongClick = menu::show) { edit(i, e) },
                    )
                }
                if (snap.has(Part.KEYS)) {
                    item {
                        val names = remote?.assigned.orEmpty().filter { infoPageOf(it.action) == i }.map { it.keyText }
                        ListItem(
                            leadingContent = { Icon(Icons.Filled.SettingsRemote, null) },
                            headlineContent = { Text(stringResource(R.string.pages_key)) },
                            supportingContent = { Text(names.joinToString(", ").ifEmpty { stringResource(R.string.pages_key_none) }) },
                            modifier = Modifier.clickable { keyFor = i },
                        )
                    }
                }
            }
            item {
                SectionTitle(stringResource(R.string.pages_all), line = true)
                ChoiceSetting(
                    stringResource(R.string.pages_close_after),
                    (CLOSE_AFTER + s.closeAfter).distinct(),
                    s.closeAfter,
                    { if (it == 0) stringResource(R.string.pages_close_never) else plural(R.plurals.pages_close_minutes, it) },
                ) { v -> scope.launch { repo.changeInfo { setInfo(closeAfter = v) } } }
                SettingRow(
                    stringResource(R.string.pages_fuel_key),
                    stringResource(if (s.hasFuelKey) R.string.pages_fuel_key_set else R.string.pages_fuel_key_missing),
                ) { fuelKey = true }
                Spacer(Modifier.height(24.dp))
            }
        }
    }

    editing?.let { e ->
        ItemDialog(e.value, new = e.item == null, needsKey = !s.hasFuelKey, onDismiss = { editing = null }) { v ->
            editing = null
            scope.launch { items(e.page) { all -> if (e.item == null) all + v else all.with(e.item) { v } } }
        }
    }
    renaming?.takeIf { it in pages.indices }?.let { i ->
        NameDialog(
            stringResource(R.string.action_rename),
            pages[i].name,
            stringResource(R.string.pages_page_name),
            max = 40,
            valid = { true },
            onDismiss = { renaming = null },
        ) { name -> scope.launch { change(null) { all -> all.with(i) { it.copy(name = name) } } } }
    }
    deleting?.takeIf { it in pages.indices }?.let { i ->
        ConfirmDialog(
            stringResource(R.string.pages_delete_page, infoPageName(s, i)),
            stringResource(R.string.pages_delete_page_text),
            stringResource(R.string.action_delete),
            onDismiss = { deleting = null },
        ) { scope.launch { change(pages.indices - i) { all -> all.filterIndexed { j, _ -> j != i } } } }
    }
    keyFor?.let { i -> PageKey(i, { keyFor = null }) { new -> scope.launch { repo.changeKeys(new) } } }
    if (fuelKey) FuelKeyDialog(set = s.hasFuelKey, onDismiss = { fuelKey = false }) { key -> scope.launch { repo.changeInfo { setInfo(fuelKey = key) } } }
}

/** Choose the key that shows page [page], or press it; [onAssign] gets the keys to change and their actions. */
@Composable
private fun PageKey(page: Int, onDone: () -> Unit, onAssign: (Map<String, String>) -> Unit) {
    val repo = LocalContext.current.app.repository
    val remote by repo.keys.collectAsStateWithLifecycle()
    var learning by rememberSaveable { mutableStateOf(false) }
    val now = remote?.assigned.orEmpty().filter { infoPageOf(it.action) == page }.map { it.key }
    // One key for each page; what opened it before does its usual again.
    fun assign(key: String?) {
        val new = (now - setOfNotNull(key)).associateWith { USUAL } + if (key == null) emptyMap() else mapOf(key to infoAction(page))
        onDone()
        onAssign(new)
    }
    if (learning) {
        LearnKeyDialog(onDone) { assign(it.key) }
    } else {
        KeyDialog(
            listOf(NamedText(LEARN, stringResource(R.string.keys_press))) + remote?.keys.orEmpty().filter { it.name !in KEPT_KEYS },
            stringResource(R.string.pages_key_none),
            onDismiss = onDone,
            selected = now.firstOrNull().orEmpty(),
        ) { k -> if (k.name == LEARN) learning = true else assign(k.name.ifEmpty { null }) }
    }
}

/** A page's [name] with the button to [add] an item, if there is room, and its [menu]. */
@Composable
private fun PageHeader(name: String, add: (@Composable () -> Unit)?, menu: @Composable () -> Unit) {
    HorizontalDivider(Modifier.padding(top = 8.dp))
    Row(verticalAlignment = Alignment.CenterVertically) {
        SectionTitle(name, Modifier.weight(1f))
        if (add != null) {
            val kinds = rememberMenu()
            Box {
                IconButton(onClick = kinds::show) { Icon(Icons.Filled.Add, stringResource(R.string.pages_add_item)) }
                Menu(kinds, add)
            }
        }
        MoreMenu(content = menu)
        Spacer(Modifier.width(4.dp))
    }
}

/** A page without anything on it yet; [kinds]: the menu of what there is. */
@Composable
private fun EmptyPage(kinds: @Composable () -> Unit) {
    val menu = rememberMenu()
    EmptyText(stringResource(R.string.pages_page_empty)) {
        Box {
            OutlinedButton(onClick = menu::show) { Text(stringResource(R.string.pages_add_item)) }
            Menu(menu, kinds)
        }
    }
}

// ---- an item ----

/** What an item shows: where, how much, which leagues and favourite teams. */
@Composable
private fun ItemDialog(item: InfoItem, new: Boolean, needsKey: Boolean, onDismiss: () -> Unit, onSave: (InfoItem) -> Unit) {
    var i by remember { mutableStateOf(item) }
    // A new one without a place begins with the search for it.
    var searching by remember { mutableStateOf(new && item.kind != "football" && item.place == null) }
    var choosing by remember { mutableStateOf(false) }
    var favourites by remember { mutableStateOf(false) }
    val complete = if (i.kind == "football") !i.leagues.isNullOrEmpty() else i.place != null
    AlertDialog(
        onDismissRequest = onDismiss,
        icon = { Icon(infoIcon(i.kind), null) },
        title = { Text(stringResource(infoLabel(i.kind))) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                if (i.kind == "football") {
                    val none = stringResource(R.string.pages_leagues_none)
                    Setting(R.string.pages_leagues, i.leagues.orEmpty().joinToString("\n") { it.name }.ifEmpty { none }) { choosing = true }
                    val teams = i.teams.orEmpty()
                    Setting(R.string.pages_teams, teams.joinToString(", ").ifEmpty { stringResource(R.string.pages_teams_none) }, !i.leagues.isNullOrEmpty()) {
                        favourites = true
                    }
                    CheckRow(stringResource(R.string.pages_show_table), i.table != false) { i = i.copy(table = it) }
                    if (teams.isNotEmpty() && i.table != false) {
                        CheckRow(stringResource(R.string.pages_highlight), i.highlight != false) { i = i.copy(highlight = it) }
                    }
                    Hint(stringResource(R.string.pages_football_note), inset = false)
                } else {
                    Setting(R.string.pages_place, i.place?.name ?: stringResource(R.string.pages_place_none)) { searching = true }
                }
                when (i.kind) {
                    "weather" -> {
                        Amount(i.days ?: 7, 2..14, { plural(R.plurals.pages_days_forecast, it) }) { i = i.copy(days = it) }
                        Amount((i.hours ?: 48) / 12, 1..6, { plural(R.plurals.pages_hours, it * 12) }) { i = i.copy(hours = it * 12) }
                        CheckRow(stringResource(R.string.pages_show_radar), i.radar != false, detail = stringResource(R.string.pages_show_radar_text)) { i = i.copy(radar = it) }
                        CheckRow(stringResource(R.string.pages_show_warnings), i.warnings != false, detail = stringResource(R.string.pages_show_warnings_text)) {
                            i = i.copy(warnings = it)
                        }
                    }
                    "fuel" -> {
                        Amount((i.km ?: 5.0).roundToInt(), 1..25, { stringResource(R.string.pages_around, it) }) { i = i.copy(km = it.toDouble()) }
                        Text(stringResource(R.string.pages_fuel_kind), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(top = 8.dp))
                        ChoiceChips(FUELS, i.fuel ?: "e5", { stringResource(fuelLabel(it)) }, inset = false) { i = i.copy(fuel = it) }
                        Hint(stringResource(if (needsKey) R.string.pages_fuel_needs_key else R.string.pages_fuel_note), inset = false)
                    }
                    "traffic" -> {
                        Amount((i.km ?: 30.0).roundToInt() / 5, 1..20, { stringResource(R.string.pages_around, it * 5) }) { i = i.copy(km = it * 5.0) }
                        CheckRow(stringResource(R.string.pages_show_works), i.works != false) { i = i.copy(works = it) }
                        CheckRow(stringResource(R.string.pages_show_reports), i.reports != false) { i = i.copy(reports = it) }
                        Hint(stringResource(R.string.pages_traffic_note), inset = false)
                    }
                }
            }
        },
        confirmButton = {
            TextButton(enabled = complete, onClick = { onSave(i) }) { Text(stringResource(if (new) R.string.action_add else R.string.action_ok)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
    if (searching) {
        PlaceDialog(onDismiss = { searching = false }) { p ->
            searching = false
            i = i.copy(place = InfoPlace(p.name, p.lat, p.lon))
        }
    }
    if (choosing) {
        LeaguesDialog(i.leagues.orEmpty(), onDismiss = { choosing = false }) { l ->
            choosing = false
            i = i.copy(leagues = l)
        }
    }
    if (favourites) {
        TeamsDialog(i.leagues.orEmpty(), i.teams.orEmpty(), onDismiss = { favourites = false }) { t ->
            favourites = false
            i = i.copy(teams = t)
        }
    }
}

@Composable
private fun Setting(title: Int, value: String, enabled: Boolean = true, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(enabled = enabled, onClick = onClick).heightIn(min = 48.dp).padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(stringResource(title), style = MaterialTheme.typography.bodyLarge)
            Text(value, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (enabled) Icon(Icons.Filled.Edit, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** A number in [range], [label] saying what it means. */
@Composable
private fun Amount(value: Int, range: IntRange, label: @Composable (Int) -> String, onChange: (Int) -> Unit) {
    LiveSlider(
        value.toFloat(),
        { onChange(it.roundToInt()) },
        Modifier.padding(top = 8.dp),
        range = range.first.toFloat()..range.last.toFloat(),
        steps = range.last - range.first - 1,
        name = label(value),
    ) { Text(label(it.roundToInt()), style = MaterialTheme.typography.bodyLarge) }
}

/** Search a place by its name or postal code. */
@Composable
private fun PlaceDialog(onDismiss: () -> Unit, onPick: (InfoFound) -> Unit) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    val places = remember { Lookup<String, List<InfoFound>>(repo, scope) { q -> infoPlaces(q, detailsLanguage()).places } }
    val found by places.state.collectAsStateWithLifecycle()
    var text by rememberSaveable { mutableStateOf("") }
    fun find(wait: Long) = places.find(text.trim().takeIf { it.length >= 2 }, wait)
    LaunchedEffect(Unit) { find(0) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.pages_place)) },
        text = {
            Column {
                // While typing, once it pauses; at once by the keyboard's search key.
                QueryField(text, { text = it; find(500) }, stringResource(R.string.pages_place_search), inset = false) { find(0) }
                if (found.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                found.error?.let { LoadError(it, places::retry) }
                if (found.result?.isEmpty() == true && !found.busy) EmptyText(stringResource(R.string.pages_place_unknown))
                LazyColumn(Modifier.heightIn(max = 320.dp)) {
                    items(found.result.orEmpty()) { p ->
                        Column(Modifier.fillMaxWidth().clickable { onPick(p) }.heightIn(min = 48.dp).padding(vertical = 8.dp)) {
                            Text(p.name, style = MaterialTheme.typography.bodyLarge)
                            Text(p.region, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** Choose the leagues of a football item: the chosen ones first, then all. */
@Composable
private fun LeaguesDialog(chosen: List<InfoLeague>, onDismiss: () -> Unit, onOk: (List<InfoLeague>) -> Unit) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    val leagues = remember { Loader(repo, scope) { infoLeagues().leagues } }
    val all by leagues.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { leagues.load() }
    var picked by remember { mutableStateOf(chosen) }
    val full = picked.size >= MAX_LEAGUES
    PickDialog(
        R.string.pages_leagues,
        { shownLeagues(all.value.orEmpty(), chosen, it) },
        key = { it.key },
        loading = all.value == null,
        error = all.error,
        onRetry = leagues::retry,
        note = R.string.pages_leagues_most.takeIf { full },
        ok = picked.isNotEmpty(),
        onDismiss = onDismiss,
        onOk = { onOk(picked) },
    ) { l ->
        val on = picked.any { it.key == l.key }
        CheckRow(l.name, on, enabled = on || !full) { v -> picked = if (v) picked + l else picked.filter { it.key != l.key } }
    }
}

/** The leagues to choose from: those [chosen] when the list opened, then [all] others, both by every word of [filter]. */
internal fun shownLeagues(all: List<InfoLeague>, chosen: List<InfoLeague>, filter: String): List<InfoLeague> =
    (chosen + all).distinctBy { it.key }.matching(searchWords(filter)) { listOf(it.name, it.key) }

/**
 * Choose favourite teams from those of the chosen [leagues], below a
 * heading for each league; the [chosen] ones first.
 */
@Composable
private fun TeamsDialog(leagues: List<InfoLeague>, chosen: List<String>, onDismiss: () -> Unit, onOk: (List<String>) -> Unit) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    // Each league's teams as they arrive.
    val loaders = remember { leagues.associate { l -> l.key to Loader(repo, scope) { infoTeams(l.key).teams } } }
    val found = loaders.mapValues { it.value.state.collectAsStateWithLifecycle().value }
    LaunchedEffect(Unit) { loaders.values.forEach { it.load() } }
    var picked by remember { mutableStateOf(chosen) }
    val full = picked.size >= MAX_TEAMS
    val title = stringResource(R.string.pages_teams_chosen)
    PickDialog(
        R.string.pages_teams,
        { teamRows(leagues, found.mapValues { t -> t.value.value.orEmpty() }, chosen, it, title) },
        key = { "${it.league} ${it.team}" },
        loading = found.values.any { it.value == null && it.error == null },
        error = found.values.firstNotNullOfOrNull { it.error },
        onRetry = { for ((league, l) in loaders) if (found[league]?.error != null) l.retry() },
        note = R.string.pages_teams_most.takeIf { full },
        onDismiss = onDismiss,
        onOk = { onOk(picked) },
    ) { r ->
        val t = r.team ?: return@PickDialog SectionTitle(r.league, inset = false)
        val on = t in picked
        CheckRow(t, on, enabled = on || !full) { v -> picked = if (v) picked + t else picked - t }
    }
}

/**
 * Ticks some of a long list: [rows] gives those that match what is typed,
 * [row] draws one, [note] says why no more can be ticked. The rest of the
 * list may still be [loading], or have failed ([error]).
 */
@Composable
private fun <T : Any> PickDialog(
    title: Int,
    rows: (query: String) -> List<T>,
    key: (T) -> String,
    loading: Boolean,
    error: String?,
    onRetry: () -> Unit,
    note: Int?,
    ok: Boolean = true,
    onDismiss: () -> Unit,
    onOk: () -> Unit,
    row: @Composable (T) -> Unit,
) {
    var query by rememberSaveable { mutableStateOf("") }
    val shown = rows(query)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(title)) },
        text = {
            Column {
                QueryField(query, { query = it }, stringResource(R.string.pages_leagues_filter), inset = false) {}
                if (shown.isEmpty() && !loading && error == null) EmptyText(stringResource(R.string.search_no_matches))
                LazyColumn(Modifier.heightIn(max = 360.dp)) {
                    items(shown, key = { key(it) }) { row(it) }
                    if (error != null) item { LoadError(error, onRetry) } else if (loading) item { Loading() }
                }
                note?.let { Hint(stringResource(it), inset = false) }
            }
        },
        confirmButton = { TextButton(enabled = ok, onClick = onOk) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** A line of the list of teams: a [team], or ([team] null) the name of the league whose teams follow. */
internal data class TeamRow(val league: String, val team: String?)

/**
 * The teams to choose from: those [chosen] when the list opened (below
 * [title]), then each league's, all by every word of [filter]. A heading
 * without teams is left out.
 */
internal fun teamRows(
    leagues: List<InfoLeague>,
    teams: Map<String, List<String>>,
    chosen: List<String>,
    filter: String,
    title: String,
): List<TeamRow> {
    val words = searchWords(filter)
    fun part(name: String, of: List<String>): List<TeamRow> {
        val shown = of.distinct().matching(words) { listOf(it) }
        return if (shown.isEmpty()) emptyList() else listOf(TeamRow(name, null)) + shown.map { TeamRow(name, it) }
    }
    return part(title, chosen) + leagues.distinctBy { it.name }.flatMap { part(it.name, teams[it.key].orEmpty()) }
}

/** The key for the fuel prices; it is sent to the player and never shown again. [onSave] with an empty one deletes it. */
@Composable
private fun FuelKeyDialog(set: Boolean, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    val ctx = LocalContext.current
    var key by remember { mutableStateOf("") }
    var deleting by rememberSaveable { mutableStateOf(false) }
    fun done(new: String) {
        onDismiss()
        onSave(new)
    }
    if (deleting) {
        ConfirmDialog(
            stringResource(R.string.pages_fuel_key_delete_title),
            stringResource(R.string.pages_fuel_key_delete_text),
            stringResource(R.string.action_delete),
            onDismiss = { deleting = false },
        ) { done("") }
        return
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.pages_fuel_key)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text(stringResource(R.string.pages_fuel_key_text))
                TextButton(onClick = { openUrl(ctx, FUEL_KEY_PAGE) }) { Text(stringResource(R.string.pages_fuel_key_get)) }
                OutlinedTextField(
                    value = key,
                    onValueChange = { key = it.trim().take(64) },
                    label = { Text(stringResource(if (set) R.string.pages_fuel_key_new else R.string.pages_fuel_key_enter)) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, autoCorrectEnabled = false),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = { TextButton(enabled = key.isNotEmpty(), onClick = { done(key) }) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = {
            Row {
                if (set) TextButton(onClick = { deleting = true }) { Text(stringResource(R.string.action_delete)) }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
            }
        },
    )
}
