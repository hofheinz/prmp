package io.github.hofheinz.prmp.ui.lights

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.LightRoutine
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.api.RoutineAction
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.tv.clock
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.TextStyle
import java.util.Date
import kotlin.math.roundToInt

/** Routines: what they do, the bounds the player checks (see the player's `routine.rs`). */
object Routines {
    const val MAX_MINUTES = 120
    const val MAX_OFF_AFTER = 240
    /** White at the end of a wake-up light: 2000 K to 6500 K. */
    const val MIRED_WARM = 500
    const val MIRED_COLD = 153
    val ALL_DAYS = (1..7).toList()
    val KINDS = listOf(RoutineAction.WAKE_UP, RoutineAction.SLEEP, RoutineAction.SCENE, RoutineAction.ATMOSPHERE, RoutineAction.OFF)

    /** The action a new routine of [kind] starts with. */
    fun action(kind: String): RoutineAction = when (kind) {
        RoutineAction.WAKE_UP -> RoutineAction(kind, minutes = 20, brightness = 254, colorTemp = 250, startBrightness = 1)
        RoutineAction.SLEEP -> RoutineAction(kind, minutes = 30)
        else -> RoutineAction(kind)
    }

    /** A new routine of [kind] ([name] its kind's name), in the only room if there is one. */
    fun template(kind: String, name: String, i: LightsInfo): LightRoutine = LightRoutine(
        name = name,
        rooms = i.rooms.singleOrNull()?.let { listOf(it.id) }.orEmpty(),
        action = action(kind),
        time = when (kind) {
            RoutineAction.WAKE_UP -> "07:00"
            RoutineAction.SLEEP -> "22:30"
            else -> "18:00"
        },
        days = if (kind == RoutineAction.WAKE_UP) (1..5).toList() else ALL_DAYS,
        onlyIfOff = kind == RoutineAction.WAKE_UP,
    )

    /** Kelvin of [mired] (rounded to 100 K). */
    fun kelvin(mired: Int): Int = ((1_000_000.0 / mired) / 100).roundToInt() * 100

    /** What is missing for the player to take [r]; null: nothing. */
    fun problem(r: LightRoutine, i: LightsInfo): Int? = when {
        r.name.isBlank() -> R.string.routine_need_name
        r.rooms.isEmpty() -> R.string.routine_need_room
        r.action.kind == RoutineAction.SCENE && (r.rooms.size != 1 || i.group(r.rooms[0])?.scenes?.none { it.id == r.action.scene } != false) ->
            R.string.routine_need_scene
        r.action.kind == RoutineAction.ATMOSPHERE && r.action.palette?.let(i::palette) == null -> R.string.routine_need_palette
        r.time != null && r.date == null && r.days.isEmpty() -> R.string.routine_need_days
        else -> null
    }
}

private val routineSaver = Saver<LightRoutine?, String>(
    save = { it?.let { r -> ApiJson.encodeToString(LightRoutine.serializer(), r) } ?: "" },
    restore = { s -> s.takeIf { it.isNotEmpty() }?.let { ApiJson.decodeFromString(LightRoutine.serializer(), it) } },
)

/** "Wake-up light", "Go to sleep" …: a kind of routine. */
@Composable
fun routineKindName(kind: String): String = stringResource(
    when (kind) {
        RoutineAction.WAKE_UP -> R.string.routine_kind_wake_up
        RoutineAction.SLEEP -> R.string.routine_kind_sleep
        RoutineAction.SCENE -> R.string.routine_kind_scene
        RoutineAction.ATMOSPHERE -> R.string.routine_kind_atmosphere
        else -> R.string.routine_kind_off
    },
)

/** "Wake-up light · Bedroom", "Scene Evening · Living room": what a routine does where. */
@Composable
fun routineSummary(i: LightsInfo, r: LightRoutine): String {
    val a = r.action
    val what = when (a.kind) {
        RoutineAction.SCENE -> stringResource(
            R.string.routine_what_scene,
            r.rooms.firstOrNull()?.let(i::group)?.scenes?.firstOrNull { it.id == a.scene }?.name ?: "?",
        )
        RoutineAction.ATMOSPHERE -> stringResource(R.string.routine_what_atmosphere, a.palette?.let { i.paletteName(it, null) } ?: "?")
        else -> routineKindName(a.kind)
    }
    val rooms = r.rooms.mapNotNull { i.group(it)?.name }
    return listOfNotNull(what, rooms.joinToString(", ").ifEmpty { null }).joinToString(" · ")
}

/** Weekdays (ISO, 1 = Monday) as the language shortens them, or "every day", "Mon–Fri". */
@Composable
private fun daysText(days: List<Int>): String {
    val locale = androidx.compose.ui.platform.LocalLocale.current.platformLocale
    return when (days.sorted()) {
        Routines.ALL_DAYS -> stringResource(R.string.routine_days_every)
        (1..5).toList() -> stringResource(R.string.routine_days_workdays)
        listOf(6, 7) -> stringResource(R.string.routine_days_weekend)
        else -> days.sorted().joinToString(", ") { DayOfWeek.of(it).getDisplayName(TextStyle.SHORT, locale) }
    }
}

/** "Mon 21 Dec" (as the language writes it) of [t] (Unix seconds), in this device's time zone. */
@Composable
private fun dayText(t: Long): String {
    val locale = androidx.compose.ui.platform.LocalLocale.current.platformLocale
    return java.text.SimpleDateFormat(android.text.format.DateFormat.getBestDateTimePattern(locale, "EEEdMMM"), locale).format(Date(t * 1000))
}

/** "07:00" (or "7:00 AM") of "HH:MM". */
private fun timeText(hm: String): String {
    val (h, m) = hm.split(':').map { it.toIntOrNull() ?: 0 }
    val t = LocalDate.now().atTime(h.coerceIn(0, 23), m.coerceIn(0, 59)).atZone(ZoneId.systemDefault()).toEpochSecond()
    return clock(t)
}

/** "Mon–Fri 07:00", "26 Dec 08:00", "only by hand": when a routine runs. */
@Composable
fun routineSchedule(r: LightRoutine): String {
    val time = r.time ?: return stringResource(R.string.routine_by_hand)
    val date = r.date?.let { runCatching { LocalDate.parse(it) }.getOrNull() }
    return if (date != null) {
        stringResource(R.string.routine_once_at, dayText(date.atStartOfDay(ZoneId.systemDefault()).toEpochSecond()), timeText(time))
    } else {
        "${daysText(r.days)} ${timeText(time)}"
    }
}

/** When a run is: "Mon 21 Dec, 06:40–07:00" for a fade, else its time. */
@Composable
private fun runText(r: LightRoutine, at: Long, start: Long): String =
    if (r.fades && start != at) "${dayText(at)}, ${clock(start)}–${clock(at)}" else "${dayText(at)}, ${clock(at)}"

/** The next run, or the skipped one and the one after it; null without one. */
@Composable
fun routineNext(r: LightRoutine): String? {
    val n = r.next ?: return null
    if (!r.enabled) return null
    return if (r.skipped) {
        val after = r.after
        if (after != null) {
            stringResource(R.string.routine_next_skipped_then, runText(r, n.at, n.start), runText(r, after.at, after.start))
        } else {
            stringResource(R.string.routine_next_skipped, runText(r, n.at, n.start))
        }
    } else {
        stringResource(R.string.routine_next, runText(r, n.at, n.start))
    }
}

/** A routine under way: what it is, how far, and Stop. */
@Composable
fun RoutineRunningCard(vm: LightsModel, i: LightsInfo, r: LightRoutine) {
    val run = r.running ?: return
    Card(Modifier.fillMaxWidth(), colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.secondaryContainer)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(
                        stringResource(if (run.tryIt) R.string.routine_trying else R.string.routine_running, r.name),
                        style = MaterialTheme.typography.titleSmall,
                    )
                    val detail = listOfNotNull(
                        routineSummary(i, r),
                        run.offMs?.let { stringResource(R.string.routine_off_at, clock(it / 1000)) },
                        if (r.fades && run.progress < 1.0) stringResource(R.string.routine_until, clock(run.endMs / 1000)) else null,
                    )
                    Text(detail.joinToString(" · "), style = MaterialTheme.typography.bodySmall)
                }
                OutlinedButton(onClick = { vm.run { stopRoutine(r.id) } }) { Text(stringResource(R.string.routine_stop)) }
            }
            if (r.fades && run.progress < 1.0) LinearProgressIndicator(progress = { run.progress.toFloat() }, modifier = Modifier.fillMaxWidth())
        }
    }
}

/** The player's clock is not set by the network: routines may run at the wrong time. */
@Composable
private fun ClockWarning(i: LightsInfo) {
    if (i.clock?.synced == false) Hint(stringResource(R.string.routine_clock_unsynced))
}

/** All routines: switch them on and off, start, try, skip, edit; new ones from a template. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RoutinesScreen(onBack: () -> Unit, onEdit: (id: Long, kind: String) -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.collectAsStateWithLifecycle()
    PollLights(vm, everyMs = 5000)
    var choosing by rememberSaveable { mutableStateOf(false) }
    var menu by rememberSaveable { mutableStateOf<Long?>(null) }
    var deleting by rememberSaveable { mutableStateOf<Long?>(null) }

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.routines)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                IconButton(onClick = { choosing = true }) { Icon(Icons.Filled.Add, stringResource(R.string.routine_new)) }
                HelpAction("lights-routines")
            },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val i = info
            if (i == null) {
                CircularProgressIndicator(Modifier.padding(32.dp))
                return@Box
            }
            LazyColumn(Modifier.widthIn(max = 840.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                item { ClockWarning(i) }
                items(i.routines.filter { it.running != null }, key = { "run${it.id}" }) { r -> RoutineRunningCard(vm, i, r) }
                if (i.routines.isEmpty()) item { Hint(stringResource(R.string.routines_none)) }
                items(i.routines, key = { "r${it.id}" }) { r ->
                    ListItem(
                        headlineContent = { Text(r.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        supportingContent = {
                            Column {
                                Text(routineSummary(i, r), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(routineSchedule(r))
                                routineNext(r)?.let { Text(it, color = MaterialTheme.colorScheme.primary) }
                            }
                        },
                        trailingContent = {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                if (r.time != null) {
                                    Switch(checked = r.enabled, onCheckedChange = { on -> vm.run { updateRoutine(r.copy(enabled = on)) } })
                                }
                                Box {
                                    IconButton(onClick = { menu = r.id }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                                    DropdownMenu(expanded = menu == r.id, onDismissRequest = { menu = null }) {
                                        if (r.running != null) {
                                            DropdownMenuItem(text = { Text(stringResource(R.string.routine_stop)) }, onClick = { menu = null; vm.run { stopRoutine(r.id) } })
                                        } else {
                                            DropdownMenuItem(text = { Text(stringResource(R.string.routine_start)) }, onClick = { menu = null; vm.run { startRoutine(r.id) } })
                                            DropdownMenuItem(text = { Text(stringResource(R.string.routine_try)) }, onClick = { menu = null; vm.run { startRoutine(r.id, tryIt = true) } })
                                        }
                                        if (r.enabled && r.next != null) {
                                            DropdownMenuItem(
                                                text = { Text(stringResource(if (r.skipped) R.string.routine_unskip else R.string.routine_skip)) },
                                                onClick = { menu = null; vm.run { skipRoutine(r.id, !r.skipped) } },
                                            )
                                        }
                                        DropdownMenuItem(text = { Text(stringResource(R.string.routine_edit)) }, onClick = { menu = null; onEdit(r.id, r.action.kind) })
                                        DropdownMenuItem(text = { Text(stringResource(R.string.action_delete)) }, onClick = { menu = null; deleting = r.id })
                                    }
                                }
                            }
                        },
                        modifier = Modifier.clickable { onEdit(r.id, r.action.kind) },
                    )
                }
                item {
                    OutlinedButton(onClick = { choosing = true }, modifier = Modifier.padding(top = 8.dp)) { Text(stringResource(R.string.routine_new)) }
                }
            }
        }
    }
    if (choosing) {
        AlertDialog(
            onDismissRequest = { choosing = false },
            title = { Text(stringResource(R.string.routine_new)) },
            text = {
                Column {
                    Routines.KINDS.forEach { k ->
                        ListItem(
                            headlineContent = { Text(routineKindName(k)) },
                            supportingContent = { Text(stringResource(kindHint(k))) },
                            modifier = Modifier.clickable { choosing = false; onEdit(0, k) },
                        )
                    }
                }
            },
            confirmButton = {},
            dismissButton = { TextButton(onClick = { choosing = false }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    val d = deleting
    val r = d?.let { info?.routineById(it) }
    if (d != null && r != null) {
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.routine_delete, r.name)) },
            confirmButton = { TextButton(onClick = { deleting = null; vm.run { deleteRoutine(d) } }) { Text(stringResource(R.string.action_delete)) } },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

private fun kindHint(kind: String): Int = when (kind) {
    RoutineAction.WAKE_UP -> R.string.routine_kind_wake_up_hint
    RoutineAction.SLEEP -> R.string.routine_kind_sleep_hint
    RoutineAction.SCENE -> R.string.routine_kind_scene_hint
    RoutineAction.ATMOSPHERE -> R.string.routine_kind_atmosphere_hint
    else -> R.string.routine_kind_off_hint
}

/** When: on weekdays, once on a date, or only by hand. */
private enum class When { DAYS, ONCE, HAND }

/**
 * A routine to edit ([id]; 0: a new one of [kind]): what it does in which
 * rooms, when, and its options; try it, start it, save it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun RoutineEditor(id: Long, kind: String, onBack: () -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.collectAsStateWithLifecycle()
    PollLights(vm, everyMs = 5000)
    // Saved as: 0 until the player has it (try and start save first).
    var saved by rememberSaveable { mutableLongStateOf(id) }
    var draft by rememberSaveable(stateSaver = routineSaver) { mutableStateOf<LightRoutine?>(null) }
    var deleting by rememberSaveable { mutableStateOf(false) }
    var picking by rememberSaveable { mutableStateOf<String?>(null) }
    val newName = routineKindName(kind)
    val i = info
    if (i != null && draft == null) {
        draft = if (id == 0L) Routines.template(kind, newName, i) else i.routineById(id)
    }

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(if (saved == 0L) R.string.routine_new else R.string.routine_edit)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("lights-routines")
                if (saved != 0L) {
                    var menu by remember { mutableStateOf(false) }
                    IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        DropdownMenuItem(text = { Text(stringResource(R.string.action_delete)) }, onClick = { menu = false; deleting = true })
                    }
                }
            },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val r = draft
            if (i == null || r == null) {
                if (i == null) CircularProgressIndicator(Modifier.padding(32.dp)) else Hint(stringResource(R.string.routine_gone), Modifier.padding(16.dp))
                return@Box
            }
            val set = { n: LightRoutine -> draft = n }
            val a = r.action
            val problem = Routines.problem(r, i)
            // Save (or create), then [then] with the routine's ID.
            fun save(then: (suspend io.github.hofheinz.prmp.api.ApiClient.(Long) -> Any?)?) {
                vm.run(after = { if (then == null) onBack() }) {
                    val res = if (saved == 0L) createRoutine(r) else updateRoutine(r.copy(id = saved))
                    if (saved == 0L) res.routine?.let { saved = it }
                    if (then != null && saved != 0L) then.invoke(this, saved) else res
                }
            }
            Column(
                Modifier.widthIn(max = 840.dp).fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                ClockWarning(i)
                i.routineById(saved)?.takeIf { it.running != null }?.let { RoutineRunningCard(vm, i, it) }
                OutlinedTextField(
                    value = r.name,
                    onValueChange = { set(r.copy(name = it.take(64))) },
                    singleLine = true,
                    label = { Text(stringResource(R.string.light_name)) },
                    modifier = Modifier.fillMaxWidth(),
                )

                SectionTitle(stringResource(R.string.routine_what))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Routines.KINDS.forEach { k ->
                        FilterChip(
                            selected = a.kind == k,
                            onClick = {
                                if (a.kind != k) {
                                    val rooms = if (k == RoutineAction.SCENE) r.rooms.take(1) else r.rooms
                                    set(r.copy(action = Routines.action(k), rooms = rooms))
                                }
                            },
                            label = { Text(routineKindName(k)) },
                        )
                    }
                }
                Text(stringResource(kindHint(a.kind)), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)

                Text(stringResource(if (a.kind == RoutineAction.SCENE) R.string.routine_room else R.string.routine_rooms), style = MaterialTheme.typography.labelLarge)
                if (i.rooms.isEmpty()) Hint(stringResource(R.string.light_no_rooms))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    i.rooms.forEach { g ->
                        FilterChip(
                            selected = g.id in r.rooms,
                            onClick = {
                                val rooms = when {
                                    a.kind == RoutineAction.SCENE -> listOf(g.id)
                                    g.id in r.rooms -> r.rooms - g.id
                                    else -> r.rooms + g.id
                                }
                                // A scene belongs to its room.
                                val action = if (a.kind == RoutineAction.SCENE && rooms != r.rooms) a.copy(scene = null) else a
                                set(r.copy(rooms = rooms, action = action))
                            },
                            label = { Text(g.name) },
                        )
                    }
                }

                when (a.kind) {
                    RoutineAction.SCENE -> {
                        val g = r.rooms.firstOrNull()?.let(i::group)
                        if (g != null) {
                            Text(stringResource(R.string.light_scenes), style = MaterialTheme.typography.labelLarge)
                            if (g.scenes.isEmpty()) Hint(stringResource(R.string.light_scenes_none))
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                g.scenes.forEach { s ->
                                    FilterChip(selected = a.scene == s.id, onClick = { set(r.copy(action = a.copy(scene = s.id))) }, label = { Text(s.name) })
                                }
                            }
                        }
                    }
                    RoutineAction.ATMOSPHERE -> {
                        Text(stringResource(R.string.light_atmosphere), style = MaterialTheme.typography.labelLarge)
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            i.palettes.forEach { p ->
                                FilterChip(
                                    selected = a.palette == p.id,
                                    onClick = { set(r.copy(action = a.copy(palette = p.id))) },
                                    label = { Text(paletteName(p)) },
                                    leadingIcon = { PaletteDots(p.colors, 12.dp) },
                                )
                            }
                        }
                    }
                    RoutineAction.WAKE_UP, RoutineAction.SLEEP -> {
                        val minutes = a.minutes ?: 20
                        IntSlider({ pluralStringResource(R.plurals.routine_fade_minutes, it, it) }, minutes, 1..Routines.MAX_MINUTES) {
                            set(r.copy(action = a.copy(minutes = it)))
                        }
                        if (a.kind == RoutineAction.WAKE_UP) {
                            val end = a.brightness ?: 254
                            val start = (a.startBrightness ?: 1).coerceAtMost(end)
                            IntSlider({ stringResource(R.string.routine_end_brightness, percent(it)) }, end, 1..254) {
                                set(r.copy(action = a.copy(brightness = it, startBrightness = start.coerceAtMost(it))))
                            }
                            // Slider from warm (left) to cold: mired falls.
                            val mired = (a.colorTemp ?: 250).coerceIn(Routines.MIRED_COLD, Routines.MIRED_WARM)
                            IntSlider(
                                { stringResource(R.string.routine_end_white, Routines.kelvin(Routines.MIRED_WARM + Routines.MIRED_COLD - it)) },
                                Routines.MIRED_WARM + Routines.MIRED_COLD - mired,
                                Routines.MIRED_COLD..Routines.MIRED_WARM,
                            ) { set(r.copy(action = a.copy(colorTemp = Routines.MIRED_WARM + Routines.MIRED_COLD - it))) }
                            IntSlider({ stringResource(R.string.routine_start_brightness, it) }, start, 1..minOf(64, end)) {
                                set(r.copy(action = a.copy(startBrightness = it)))
                            }
                            Text(stringResource(R.string.routine_start_brightness_hint), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }

                SectionTitle(stringResource(R.string.routine_when))
                val mode = when {
                    r.time == null -> When.HAND
                    r.date != null -> When.ONCE
                    else -> When.DAYS
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = mode == When.DAYS,
                        onClick = { set(r.copy(time = r.time ?: "07:00", date = null, days = r.days.ifEmpty { Routines.ALL_DAYS })) },
                        label = { Text(stringResource(R.string.routine_when_days)) },
                    )
                    FilterChip(
                        selected = mode == When.ONCE,
                        onClick = { set(r.copy(time = r.time ?: "07:00", date = r.date ?: LocalDate.now().plusDays(1).toString())) },
                        label = { Text(stringResource(R.string.routine_when_once)) },
                    )
                    FilterChip(
                        selected = mode == When.HAND,
                        onClick = { set(r.copy(time = null, date = null)) },
                        label = { Text(stringResource(R.string.routine_by_hand)) },
                    )
                }
                if (mode == When.HAND) {
                    Text(stringResource(R.string.routine_by_hand_hint), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                } else {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                        OutlinedButton(onClick = { picking = "time" }) { Text(timeText(r.time ?: "07:00")) }
                        if (mode == When.ONCE) {
                            val date = r.date?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: LocalDate.now()
                            OutlinedButton(onClick = { picking = "date" }) { Text(dayText(date.atStartOfDay(ZoneId.systemDefault()).toEpochSecond())) }
                        }
                    }
                    if (mode == When.DAYS) {
                        val locale = androidx.compose.ui.platform.LocalLocale.current.platformLocale
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            (1..7).forEach { d ->
                                FilterChip(
                                    selected = d in r.days,
                                    onClick = { set(r.copy(days = if (d in r.days) r.days - d else (r.days + d).sorted())) },
                                    label = { Text(DayOfWeek.of(d).getDisplayName(TextStyle.SHORT, locale)) },
                                )
                            }
                        }
                    }
                    if (r.fades) {
                        val m = a.minutes ?: 20
                        Text(
                            if (a.kind == RoutineAction.WAKE_UP) pluralStringResource(R.plurals.routine_wake_up_when, m, m, timeText(r.time ?: "07:00"))
                            else pluralStringResource(R.plurals.routine_sleep_when, m, timeText(r.time ?: "22:30"), m),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    // The next run as the player has it, while the schedule is as saved.
                    i.routineById(saved)
                        ?.takeIf { s -> (s.time to s.days) == (r.time to r.days) && (s.date to s.enabled) == (r.date to r.enabled) && s.action == r.action }
                        ?.let { routineNext(it) }
                        ?.let { Text(it, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodySmall) }
                    LabelledSwitch(stringResource(R.string.routine_only_if_off), stringResource(R.string.routine_only_if_off_hint), r.onlyIfOff) {
                        set(r.copy(onlyIfOff = it))
                    }
                }
                LabelledSwitch(stringResource(R.string.routine_off_after), stringResource(R.string.routine_off_after_hint), r.offAfter != null) {
                    set(r.copy(offAfter = if (it) 60 else null))
                }
                r.offAfter?.let { off ->
                    IntSlider({ pluralStringResource(R.plurals.routine_off_after_minutes, it, it) }, off, 5..Routines.MAX_OFF_AFTER, step = 5) {
                        set(r.copy(offAfter = it))
                    }
                }
                if (mode != When.HAND) {
                    LabelledSwitch(stringResource(R.string.routine_enabled), null, r.enabled) { set(r.copy(enabled = it)) }
                }

                problem?.let { Text(stringResource(it), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall) }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    OutlinedButton(enabled = problem == null, onClick = { save { id -> startRoutine(id, tryIt = true) } }) { Text(stringResource(R.string.routine_try)) }
                    OutlinedButton(enabled = problem == null, onClick = { save { id -> startRoutine(id) } }) { Text(stringResource(R.string.routine_start)) }
                    Spacer(Modifier.weight(1f))
                    Button(enabled = problem == null, onClick = { save(null) }) { Text(stringResource(R.string.action_save)) }
                }
                Text(stringResource(R.string.routine_try_hint), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }

    val r = draft
    when (picking) {
        "time" -> if (r != null) {
            val (h, m) = (r.time ?: "07:00").split(':').map { it.toIntOrNull() ?: 0 }
            val state = rememberTimePickerState(initialHour = h, initialMinute = m, is24Hour = android.text.format.DateFormat.is24HourFormat(LocalContext.current))
            AlertDialog(
                onDismissRequest = { picking = null },
                text = { TimePicker(state) },
                confirmButton = {
                    TextButton(onClick = {
                        picking = null
                        draft = r.copy(time = "%02d:%02d".format(state.hour, state.minute))
                    }) { Text(stringResource(R.string.action_ok)) }
                },
                dismissButton = { TextButton(onClick = { picking = null }) { Text(stringResource(R.string.action_cancel)) } },
            )
        }
        "date" -> if (r != null) {
            val today = LocalDate.now()
            val initial = r.date?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: today
            // The picker counts in UTC days.
            val state = rememberDatePickerState(
                initialSelectedDateMillis = initial.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli(),
                selectableDates = object : SelectableDates {
                    override fun isSelectableDate(utcTimeMillis: Long) =
                        !Instant.ofEpochMilli(utcTimeMillis).atZone(ZoneOffset.UTC).toLocalDate().isBefore(today)
                },
            )
            DatePickerDialog(
                onDismissRequest = { picking = null },
                confirmButton = {
                    TextButton(onClick = {
                        picking = null
                        state.selectedDateMillis?.let { ms ->
                            draft = r.copy(date = Instant.ofEpochMilli(ms).atZone(ZoneOffset.UTC).toLocalDate().toString())
                        }
                    }) { Text(stringResource(R.string.action_ok)) }
                },
                dismissButton = { TextButton(onClick = { picking = null }) { Text(stringResource(R.string.action_cancel)) } },
            ) { DatePicker(state) }
        }
    }
    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text(stringResource(R.string.routine_delete, r?.name.orEmpty())) },
            confirmButton = {
                TextButton(onClick = { deleting = false; vm.run(after = { onBack() }) { deleteRoutine(saved) } }) { Text(stringResource(R.string.action_delete)) }
            },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

/** Brightness 1–254 as a percentage. */
private fun percent(b: Int): Int = (b * 100f / 254f).roundToInt().coerceAtLeast(1)

/** A whole-number slider with its label (showing the value while it moves), set when released. */
@Composable
private fun IntSlider(label: @Composable (Int) -> String, value: Int, range: IntRange, step: Int = 1, onSet: (Int) -> Unit) {
    var v by remember(value) { mutableFloatStateOf(value.toFloat()) }
    Text(label(((v / step).roundToInt() * step).coerceIn(range.first, range.last)), style = MaterialTheme.typography.labelMedium)
    Slider(
        value = v,
        onValueChange = { v = it },
        onValueChangeFinished = { onSet(((v / step).roundToInt() * step).coerceIn(range.first, range.last)) },
        valueRange = range.first.toFloat()..range.last.toFloat(),
    )
}

/** A switch with a label and a line of explanation. */
@Composable
private fun LabelledSwitch(label: String, hint: String?, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().clickable { onChange(!checked) }.padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(label, style = MaterialTheme.typography.bodyLarge)
            if (hint != null) Text(hint, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Switch(checked = checked, onCheckedChange = onChange)
    }
}
