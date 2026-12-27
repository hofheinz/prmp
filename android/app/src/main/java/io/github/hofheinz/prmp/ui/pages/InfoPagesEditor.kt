package io.github.hofheinz.prmp.ui.pages

import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ArrowDownward
import androidx.compose.material.icons.filled.ArrowUpward
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.SettingsRemote
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.InfoFound
import io.github.hofheinz.prmp.api.InfoItem
import io.github.hofheinz.prmp.api.InfoLeague
import io.github.hofheinz.prmp.api.InfoPage
import io.github.hofheinz.prmp.api.InfoPlace
import io.github.hofheinz.prmp.api.NamedText
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.ui.MenuItem
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.openUrl
import io.github.hofheinz.prmp.ui.settings.Choice
import io.github.hofheinz.prmp.ui.settings.KeyDialog
import io.github.hofheinz.prmp.ui.settings.LearnKeyDialog
import io.github.hofheinz.prmp.ui.settings.USUAL
import io.github.hofheinz.prmp.ui.settings.actionName
import io.github.hofheinz.prmp.ui.settings.actionValue
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.io.IOException
import kotlin.math.roundToInt

/** Minutes after which a page closes by itself; 0: it stays. */
private val CLOSE_AFTER = listOf(1, 2, 5, 10, 20, 30, 60, 0)
/** How many leagues an item can have. */
private const val MAX_LEAGUES = 8

/** How many favourite teams an item can have. */
private const val MAX_TEAMS = 20
private const val FUEL_KEY_PAGE = "https://creativecommons.tankerkoenig.de/"

// ---- changes (pure, tested) ----

/** [this] with entry [i] moved by [by]. */
internal fun <T> List<T>.moved(i: Int, by: Int): List<T> {
    val to = i + by
    if (i !in indices || to !in indices) return this
    return toMutableList().apply { add(to, removeAt(i)) }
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

/** What is being edited: item [item] of page [page], or a new one (not in the page yet). */
private data class Editing(val page: Int, val item: Int?, val value: InfoItem)

/** Set the information pages up: their items, the keys that open them, the fuel prices' key. Saved at once. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun InfoPagesEditor(onBack: () -> Unit) {
    val ctx = LocalContext.current
    val repo = ctx.app.repository
    val scope = rememberCoroutineScope()
    val settings by repo.info.collectAsStateWithLifecycle()
    val snap by repo.status.collectAsStateWithLifecycle()
    val caps = snap?.status?.server?.capabilities.orEmpty()
    val remote by repo.keys.collectAsStateWithLifecycle()
    val assigned = remote?.assigned.orEmpty().associate { it.key to it.action }
    var editing by remember { mutableStateOf<Editing?>(null) }
    var naming by remember { mutableStateOf<Int?>(null) }
    var deleting by remember { mutableStateOf<Int?>(null) }
    var keyFor by remember { mutableStateOf<Int?>(null) }
    var learnFor by remember { mutableStateOf<Int?>(null) }
    var closing by remember { mutableStateOf(false) }
    var fuelKey by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        repo.refreshInfo()
        repo.refreshKeys()
    }
    val s = settings
    val pages = s?.pages.orEmpty()

    fun save(new: List<InfoPage>, order: List<Int>? = null) {
        scope.launch {
            if (repo.changeInfo { setInfo(pages = new) } && order != null) {
                val keys = keysAfter(assigned, order)
                if (keys.isNotEmpty()) repo.changeKeys(keys)
            }
        }
    }
    fun change(page: Int, f: (List<InfoItem>) -> List<InfoItem>) =
        save(pages.mapIndexed { i, p -> if (i == page) p.copy(items = f(p.items)) else p })

    val home = stringResource(R.string.pages_page_home)
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.pages_edit)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("info-pages") },
        )
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
            Column(Modifier.widthIn(max = 840.dp).fillMaxWidth()) {
                Text(
                    stringResource(R.string.pages_edit_text),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 16.dp),
                )
                if (s == null) {
                    CircularProgressIndicator(Modifier.padding(32.dp).align(Alignment.CenterHorizontally))
                    return@Column
                }
                pages.forEachIndexed { i, p ->
                    PageHeader(
                        infoPageName(s, i),
                        onRename = { naming = i },
                        onUp = { save(pages.moved(i, -1), pages.indices.toList().moved(i, -1)) }.takeIf { i > 0 },
                        onDown = { save(pages.moved(i, 1), pages.indices.toList().moved(i, 1)) }.takeIf { i < pages.lastIndex },
                        onDelete = { deleting = i },
                    )
                    p.items.forEachIndexed { j, item ->
                        ItemRow(
                            item,
                            onOpen = { editing = Editing(i, j, item) },
                            onUp = { change(i) { it.moved(j, -1) } }.takeIf { j > 0 },
                            onDown = { change(i) { it.moved(j, 1) } }.takeIf { j < p.items.lastIndex },
                            onRemove = { change(i) { it - item } },
                        )
                    }
                    if (p.items.size < s.maxItems) {
                        // The place most likely meant: one there is already.
                        val place = (p.items + pages.flatMap { it.items }).firstNotNullOfOrNull { it.place }
                        AddItem { kind -> editing = Editing(i, null, newItem(kind, place)) }
                    }
                    if ("keys" in caps) {
                        val names = remote?.assigned.orEmpty().filter { infoPageOf(it.action) == i }.map { it.keyText }
                        ListItem(
                            leadingContent = { Icon(Icons.Filled.SettingsRemote, null) },
                            headlineContent = { Text(stringResource(R.string.pages_key)) },
                            supportingContent = { Text(names.joinToString(", ").ifEmpty { stringResource(R.string.pages_key_none) }) },
                            modifier = Modifier.clickable { keyFor = i },
                        )
                    }
                }
                if (pages.size < s.maxPages) {
                    OutlinedButton(
                        onClick = { if (pages.isEmpty()) save(listOf(InfoPage(home, emptyList()))) else naming = pages.size },
                        modifier = Modifier.padding(16.dp),
                    ) {
                        Icon(Icons.Filled.Add, null, Modifier.size(18.dp))
                        Text(stringResource(R.string.pages_add_page), Modifier.padding(start = 8.dp))
                    }
                }
                HorizontalDivider(Modifier.padding(top = 8.dp))
                ListItem(
                    headlineContent = { Text(stringResource(R.string.pages_close_after)) },
                    supportingContent = { Text(closeAfterText(s.closeAfter)) },
                    modifier = Modifier.clickable { closing = true },
                )
                ListItem(
                    headlineContent = { Text(stringResource(R.string.pages_fuel_key)) },
                    supportingContent = { Text(stringResource(if (s.fuelKey) R.string.pages_fuel_key_set else R.string.pages_fuel_key_missing)) },
                    modifier = Modifier.clickable { fuelKey = true },
                )
                Spacer(Modifier.height(24.dp))
            }
        }
    }

    editing?.let { e ->
        ItemDialog(e.value, new = e.item == null, needsKey = s?.fuelKey == false, onDismiss = { editing = null }) { v ->
            editing = null
            change(e.page) { items -> if (e.item == null) items + v else items.mapIndexed { j, old -> if (j == e.item) v else old } }
        }
    }
    naming?.let { i ->
        PageNameDialog(pages.getOrNull(i)?.name.orEmpty(), new = i == pages.size, onDismiss = { naming = null }) { name ->
            naming = null
            save(if (i < pages.size) pages.mapIndexed { j, p -> if (j == i) p.copy(name = name) else p } else pages + InfoPage(name, emptyList()))
        }
    }
    deleting?.let { i ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.pages_delete_page, infoPageName(s, i))) },
            text = { Text(stringResource(R.string.pages_delete_page_text)) },
            confirmButton = {
                TextButton(onClick = { deleting = null; save(pages.filterIndexed { j, _ -> j != i }, pages.indices.filter { it != i }) }) {
                    Text(stringResource(R.string.action_remove))
                }
            },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    // One key for each page; what opened it before does its usual again.
    fun assign(page: Int, key: String?) {
        val before = assigned.filterValues { infoPageOf(it) == page }.keys.filter { it != key }
        val new = before.associateWith { USUAL } + if (key == null) emptyMap() else mapOf(key to infoAction(page))
        scope.launch { repo.changeKeys(new) }
    }
    keyFor?.let { i ->
        val now = assigned.filterValues { infoPageOf(it) == i }.keys.firstOrNull()
        KeyDialog(
            listOf(NamedText(LEARN, stringResource(R.string.keys_press))) + remote?.keys.orEmpty().filter { it.name !in KEPT_KEYS },
            stringResource(R.string.pages_key_none),
            onDismiss = { keyFor = null },
            selected = now.orEmpty(),
        ) { k ->
            keyFor = null
            if (k.name == LEARN) learnFor = i else assign(i, k.name.ifEmpty { null })
        }
    }
    learnFor?.let { i ->
        LearnKeyDialog({ learnFor = null }) { l ->
            learnFor = null
            assign(i, l.key)
        }
    }
    if (closing && s != null) {
        Choice(R.string.pages_close_after, (CLOSE_AFTER + s.closeAfter).distinct(), s.closeAfter, { closeAfterText(it) }, { closing = false }) { v ->
            scope.launch { repo.changeInfo { setInfo(closeAfter = v) } }
        }
    }
    if (fuelKey) {
        FuelKeyDialog(set = s?.fuelKey == true, onDismiss = { fuelKey = false }, onPage = { openUrl(ctx, FUEL_KEY_PAGE) }) { key ->
            fuelKey = false
            scope.launch { repo.changeInfo { setInfo(fuelKey = key) } }
        }
    }
}

@Composable
private fun closeAfterText(minutes: Int): String =
    if (minutes == 0) stringResource(R.string.pages_close_never) else pluralStringResource(R.plurals.pages_close_minutes, minutes, minutes)

/** A page's name with its menu. */
@Composable
private fun PageHeader(name: String, onRename: () -> Unit, onUp: (() -> Unit)?, onDown: (() -> Unit)?, onDelete: () -> Unit) {
    HorizontalDivider(Modifier.padding(top = 16.dp))
    Row(Modifier.padding(start = 16.dp, top = 4.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(name, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary, modifier = Modifier.weight(1f))
        MoreMenu(onUp, onDown) { done ->
            MenuItem(R.string.action_rename, Icons.Filled.Edit) { done(); onRename() }
            MenuItem(R.string.action_remove, Icons.Filled.Delete) { done(); onDelete() }
        }
    }
}

@Composable
private fun ItemRow(item: InfoItem, onOpen: () -> Unit, onUp: (() -> Unit)?, onDown: (() -> Unit)?, onRemove: () -> Unit) {
    ListItem(
        leadingContent = { Icon(infoIcon(item.kind), null) },
        headlineContent = { Text(stringResource(infoLabel(item.kind))) },
        supportingContent = { Text(infoSummary(item)) },
        trailingContent = {
            MoreMenu(onUp, onDown) { done -> MenuItem(R.string.action_remove, Icons.Filled.Delete) { done(); onRemove() } }
        },
        modifier = Modifier.clickable(onClick = onOpen),
    )
}

/** The menu of a page or an item: move it up or down, and [more]. */
@Composable
private fun MoreMenu(onUp: (() -> Unit)?, onDown: (() -> Unit)?, more: @Composable (done: () -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            onUp?.let { MenuItem(R.string.pages_move_up, Icons.Filled.ArrowUpward) { open = false; it() } }
            onDown?.let { MenuItem(R.string.pages_move_down, Icons.Filled.ArrowDownward) { open = false; it() } }
            more { open = false }
        }
    }
}

@Composable
private fun AddItem(onAdd: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box(Modifier.padding(horizontal = 8.dp)) {
        TextButton(onClick = { open = true }) {
            Icon(Icons.Filled.Add, null, Modifier.size(18.dp))
            Text(stringResource(R.string.pages_add_item), Modifier.padding(start = 8.dp))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            for (k in INFO_KINDS) MenuItem(infoLabel(k), infoIcon(k)) { open = false; onAdd(k) }
        }
    }
}

@Composable
private fun PageNameDialog(name: String, new: Boolean, onDismiss: () -> Unit, onOk: (String) -> Unit) {
    var text by remember { mutableStateOf(name) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(if (new) R.string.pages_add_page else R.string.action_rename)) },
        text = {
            OutlinedTextField(
                value = text,
                onValueChange = { text = it.take(40) },
                label = { Text(stringResource(R.string.pages_page_name)) },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = { TextButton(onClick = { onOk(text.trim()) }) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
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
    val snap by LocalContext.current.app.repository.status.collectAsStateWithLifecycle()
    val withTeams = "info_teams" in snap?.status?.server?.capabilities.orEmpty()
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
                    if (withTeams) {
                        Setting(R.string.pages_teams, teams.joinToString(", ").ifEmpty { stringResource(R.string.pages_teams_none) }) {
                            if (!i.leagues.isNullOrEmpty()) favourites = true
                        }
                    }
                    Toggle(R.string.pages_show_table, null, i.table != false) { i = i.copy(table = it) }
                    if (withTeams && teams.isNotEmpty() && i.table != false) {
                        Toggle(R.string.pages_highlight, null, i.highlight != false) { i = i.copy(highlight = it) }
                    }
                    Note(R.string.pages_football_note)
                } else {
                    Setting(R.string.pages_place, i.place?.name ?: stringResource(R.string.pages_place_none)) { searching = true }
                }
                when (i.kind) {
                    "weather" -> {
                        val days = i.days ?: 7
                        Amount(pluralStringResource(R.plurals.pages_days_forecast, days, days), days, 2, 14) { i = i.copy(days = it) }
                        val hours = i.hours ?: 48
                        Amount(pluralStringResource(R.plurals.pages_hours, hours, hours), hours / 12, 1, 6) { i = i.copy(hours = it * 12) }
                        Toggle(R.string.pages_show_radar, R.string.pages_show_radar_text, i.radar != false) { i = i.copy(radar = it) }
                        Toggle(R.string.pages_show_warnings, R.string.pages_show_warnings_text, i.warnings != false) { i = i.copy(warnings = it) }
                    }
                    "fuel" -> {
                        val km = (i.km ?: 5.0).roundToInt()
                        Amount(stringResource(R.string.pages_around, km), km, 1, 25) { i = i.copy(km = it.toDouble()) }
                        Text(stringResource(R.string.pages_fuel_kind), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(top = 8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            for (f in FUELS) {
                                FilterChip(selected = f == (i.fuel ?: "e5"), onClick = { i = i.copy(fuel = f) }, label = { Text(stringResource(fuelLabel(f))) })
                            }
                        }
                        Note(if (needsKey) R.string.pages_fuel_needs_key else R.string.pages_fuel_note)
                    }
                    "traffic" -> {
                        val km = (i.km ?: 30.0).roundToInt()
                        Amount(stringResource(R.string.pages_around, km), km / 5, 1, 20) { i = i.copy(km = it * 5.0) }
                        Toggle(R.string.pages_show_works, null, i.works != false) { i = i.copy(works = it) }
                        Toggle(R.string.pages_show_reports, null, i.reports != false) { i = i.copy(reports = it) }
                        Note(R.string.pages_traffic_note)
                    }
                }
            }
        },
        confirmButton = {
            TextButton(enabled = complete, onClick = { onSave(i) }) { Text(stringResource(if (new) R.string.pages_add else R.string.action_ok)) }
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
private fun Setting(title: Int, value: String, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(stringResource(title), style = MaterialTheme.typography.bodyLarge)
            Text(value, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Icon(Icons.Filled.Edit, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun Toggle(title: Int, text: Int?, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().toggleable(on, role = Role.Switch, onValueChange = onChange).padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(stringResource(title), style = MaterialTheme.typography.bodyLarge)
            text?.let { Text(stringResource(it), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
        Switch(checked = on, onCheckedChange = null)
    }
}

/** A number from [from] to [to], [label] saying what it means now. */
@Composable
private fun Amount(label: String, value: Int, from: Int, to: Int, onChange: (Int) -> Unit) {
    Column(Modifier.padding(top = 8.dp)) {
        Text(label, style = MaterialTheme.typography.bodyLarge)
        Slider(
            value = value.coerceIn(from, to).toFloat(),
            onValueChange = { onChange(it.roundToInt()) },
            valueRange = from.toFloat()..to.toFloat(),
            steps = (to - from - 1).coerceAtLeast(0),
        )
    }
}

@Composable
private fun Note(text: Int) {
    Text(
        stringResource(text),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 8.dp),
    )
}

/** An error's text, or null; what the search found so far otherwise. */
private suspend fun <T> tryTo(repo: PlayerRepository, block: suspend PlayerRepository.() -> T): Result<T> = try {
    Result.success(repo.block())
} catch (e: IOException) {
    Result.failure(e)
}

/** Search a place by its name or postal code. */
@Composable
private fun PlaceDialog(onDismiss: () -> Unit, onPick: (InfoFound) -> Unit) {
    val repo = LocalContext.current.app.repository
    var query by remember { mutableStateOf("") }
    var now by remember { mutableIntStateOf(0) }
    var found by remember { mutableStateOf<List<InfoFound>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    LaunchedEffect(query, now) {
        val q = query.trim()
        if (q.length < 2) {
            found = null
            return@LaunchedEffect
        }
        // While typing, once it pauses; at once by the keyboard's search key.
        if (now == 0) delay(500)
        busy = true
        tryTo(repo) { api?.infoPlaces(q, infoLanguage())?.places.orEmpty() }
            .onSuccess { found = it; error = null }
            .onFailure { error = it.message ?: it.toString() }
        busy = false
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.pages_place)) },
        text = {
            Column {
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it; now = 0 },
                    label = { Text(stringResource(R.string.pages_place_search)) },
                    leadingIcon = { Icon(Icons.Filled.Search, null) },
                    trailingIcon = { if (busy) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    keyboardActions = KeyboardActions(onSearch = { now++ }),
                    modifier = Modifier.fillMaxWidth(),
                )
                error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(top = 8.dp)) }
                if (found?.isEmpty() == true && !busy) Text(stringResource(R.string.pages_place_unknown), modifier = Modifier.padding(top = 12.dp))
                LazyColumn(Modifier.heightIn(max = 320.dp)) {
                    items(found.orEmpty()) { p ->
                        ListItem(
                            headlineContent = { Text(p.name) },
                            supportingContent = { Text(p.region) },
                            modifier = Modifier.clickable { onPick(p) },
                        )
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** Choose the leagues of a football item: the chosen ones first, then all, filtered by name. */
@Composable
private fun LeaguesDialog(chosen: List<InfoLeague>, onDismiss: () -> Unit, onOk: (List<InfoLeague>) -> Unit) {
    val repo = LocalContext.current.app.repository
    var picked by remember { mutableStateOf(chosen) }
    var filter by remember { mutableStateOf("") }
    var all by remember { mutableStateOf<List<InfoLeague>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) {
        tryTo(repo) { api?.infoLeagues()?.leagues.orEmpty() }.onSuccess { all = it }.onFailure { error = it.message ?: it.toString() }
    }
    val shown = shownLeagues(all.orEmpty(), chosen, filter)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.pages_leagues)) },
        text = {
            Column {
                OutlinedTextField(
                    value = filter,
                    onValueChange = { filter = it },
                    label = { Text(stringResource(R.string.pages_leagues_filter)) },
                    leadingIcon = { Icon(Icons.Filled.Search, null) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(top = 8.dp)) }
                if (all == null && error == null) CircularProgressIndicator(Modifier.padding(16.dp).size(24.dp), strokeWidth = 2.dp)
                LazyColumn(Modifier.heightIn(max = 360.dp)) {
                    items(shown, key = { it.key }) { l ->
                        val on = picked.any { it.key == l.key }
                        Row(
                            Modifier.fillMaxWidth()
                                .toggleable(on, enabled = on || picked.size < MAX_LEAGUES, role = Role.Checkbox) { v ->
                                    picked = if (v) picked + l else picked.filter { it.key != l.key }
                                }
                                .padding(vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(checked = on, onCheckedChange = null, enabled = on || picked.size < MAX_LEAGUES)
                            Text(l.name, Modifier.padding(start = 12.dp))
                        }
                    }
                }
                if (picked.size >= MAX_LEAGUES) Note(R.string.pages_leagues_most)
            }
        },
        confirmButton = { TextButton(enabled = picked.isNotEmpty(), onClick = { onOk(picked) }) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** The leagues to choose from: those [chosen] when the list opened, then [all] others, both by every word of [filter]. */
internal fun shownLeagues(all: List<InfoLeague>, chosen: List<InfoLeague>, filter: String): List<InfoLeague> {
    val words = filter.lowercase().split(' ').filter { it.isNotEmpty() }
    return (chosen + all).distinctBy { it.key }.filter { l -> words.all { it in l.name.lowercase() || it in l.key.lowercase() } }
}

/**
 * Choose favourite teams from those of the chosen [leagues], below a
 * heading for each league; the [chosen] ones first.
 */
@Composable
private fun TeamsDialog(leagues: List<InfoLeague>, chosen: List<String>, onDismiss: () -> Unit, onOk: (List<String>) -> Unit) {
    val repo = LocalContext.current.app.repository
    var picked by remember { mutableStateOf(chosen) }
    var filter by remember { mutableStateOf("") }
    // Each league's teams as they arrive, or why there are none.
    var found by remember { mutableStateOf(mapOf<String, Result<List<String>>>()) }
    LaunchedEffect(Unit) {
        for (l in leagues) {
            launch {
                val r = tryTo(repo) { api?.infoTeams(l.key)?.teams.orEmpty() }
                found = found + (l.key to r)
            }
        }
    }
    val title = stringResource(R.string.pages_teams_chosen)
    val rows = teamRows(leagues, found.mapValues { it.value.getOrDefault(emptyList()) }, chosen, filter, title)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.pages_teams)) },
        text = {
            Column {
                OutlinedTextField(
                    value = filter,
                    onValueChange = { filter = it },
                    label = { Text(stringResource(R.string.pages_leagues_filter)) },
                    leadingIcon = { Icon(Icons.Filled.Search, null) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
                found.values.firstNotNullOfOrNull { it.exceptionOrNull() }?.let {
                    Text(it.message ?: it.toString(), color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(top = 8.dp))
                }
                LazyColumn(Modifier.heightIn(max = 360.dp)) {
                    items(rows, key = { "${it.league} ${it.team}" }) { r ->
                        val t = r.team
                        if (t == null) {
                            Text(
                                r.league,
                                style = MaterialTheme.typography.titleSmall,
                                color = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.padding(top = 12.dp, bottom = 4.dp).semantics { heading() },
                            )
                            return@items
                        }
                        val on = t in picked
                        Row(
                            Modifier.fillMaxWidth()
                                .toggleable(on, enabled = on || picked.size < MAX_TEAMS, role = Role.Checkbox) { v ->
                                    picked = if (v) picked + t else picked - t
                                }
                                .padding(vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(checked = on, onCheckedChange = null, enabled = on || picked.size < MAX_TEAMS)
                            Text(t, Modifier.padding(start = 12.dp))
                        }
                    }
                }
                if (found.size < leagues.size) CircularProgressIndicator(Modifier.padding(16.dp).size(24.dp), strokeWidth = 2.dp)
                if (picked.size >= MAX_TEAMS) Note(R.string.pages_teams_most)
            }
        },
        confirmButton = { TextButton(onClick = { onOk(picked) }) { Text(stringResource(R.string.action_ok)) } },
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
    val words = filter.lowercase().split(' ').filter { it.isNotEmpty() }
    fun part(name: String, of: List<String>): List<TeamRow> {
        val shown = of.distinct().filter { t -> words.all { it in t.lowercase() } }
        return if (shown.isEmpty()) emptyList() else listOf(TeamRow(name, null)) + shown.map { TeamRow(name, it) }
    }
    return part(title, chosen) + leagues.distinctBy { it.name }.flatMap { part(it.name, teams[it.key].orEmpty()) }
}

/** The key for the fuel prices; it is sent to the player and never shown again. */
@Composable
private fun FuelKeyDialog(set: Boolean, onDismiss: () -> Unit, onPage: () -> Unit, onSave: (String) -> Unit) {
    var key by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.pages_fuel_key)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                Text(stringResource(R.string.pages_fuel_key_text))
                TextButton(onClick = onPage) { Text(stringResource(R.string.pages_fuel_key_get)) }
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
        confirmButton = { TextButton(enabled = key.isNotEmpty(), onClick = { onSave(key) }) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = {
            Row {
                if (set) TextButton(onClick = { onSave("") }) { Text(stringResource(R.string.action_remove)) }
                TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
            }
        },
    )
}
