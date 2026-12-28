package io.github.hofheinz.prmp.ui.lights

import androidx.annotation.StringRes
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Bedtime
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.EventAvailable
import androidx.compose.material.icons.filled.EventBusy
import androidx.compose.material.icons.filled.Lightbulb
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material.icons.filled.WbSunny
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SelectableDates
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.LightRoutine
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.api.RoutineAction
import io.github.hofheinz.prmp.ui.clock
import io.github.hofheinz.prmp.ui.components.AddMenu
import io.github.hofheinz.prmp.ui.components.ChoiceChip
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.Menu
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.components.rememberLeaving
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.weekday
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.TextStyle
import java.util.Locale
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
    val locale = LocalLocale.current.platformLocale
    return when (days.sorted()) {
        Routines.ALL_DAYS -> stringResource(R.string.routine_days_every)
        (1..5).toList() -> stringResource(R.string.routine_days_workdays)
        listOf(6, 7) -> stringResource(R.string.routine_days_weekend)
        else -> days.sorted().joinToString(", ") { DayOfWeek.of(it).getDisplayName(TextStyle.SHORT, locale) }
    }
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
        stringResource(R.string.routine_once_at, weekday(date.atStartOfDay(ZoneId.systemDefault()).toEpochSecond()), timeText(time))
    } else {
        "${daysText(r.days)} ${timeText(time)}"
    }
}

/** When a run is: "Mon 21 Dec, 06:40–07:00" for a fade, else its time. */
@Composable
private fun runText(r: LightRoutine, at: Long, start: Long): String =
    if (r.fades && start != at) "${weekday(at)}, ${clock(start)}–${clock(at)}" else "${weekday(at)}, ${clock(at)}"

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

/** A routine under way: what it is, how far it is, and a button to end it. */
@Composable
fun RoutineRunningCard(vm: LightsModel, i: LightsInfo, r: LightRoutine) {
    val run = r.running ?: return
    val fading = r.fades && run.progress < 1.0
    Card(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 6.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.secondaryContainer),
    ) {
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
                        if (fading) stringResource(R.string.routine_until, clock(run.endMs / 1000)) else null,
                    )
                    Text(detail.joinToString(" · "), style = MaterialTheme.typography.bodySmall)
                }
                OutlinedButton(onClick = { vm.run { stopRoutine(r.id) } }) { Text(stringResource(R.string.action_end)) }
            }
            if (fading) LinearProgressIndicator(progress = { run.progress.toFloat() }, modifier = Modifier.fillMaxWidth())
        }
    }
}

/** While the player's clock is not set by the network: routines may run at the wrong time. */
private fun LazyListScope.clockWarning(i: LightsInfo) {
    if (i.clock?.synced == false) item(key = "clock") { Hint(stringResource(R.string.routine_clock_unsynced)) }
}

/** How often the routines are asked for: those under way go on without events. */
private const val ROUTINES_MS = 5_000L

private fun kindIcon(kind: String): ImageVector = when (kind) {
    RoutineAction.WAKE_UP -> Icons.Filled.WbSunny
    RoutineAction.SLEEP -> Icons.Filled.Bedtime
    RoutineAction.SCENE -> Icons.Filled.Lightbulb
    RoutineAction.ATMOSPHERE -> Icons.Filled.Palette
    else -> Icons.Filled.PowerSettingsNew
}

/** The kinds of routine, in a menu that adds one. */
@Composable
private fun KindItems(onKind: (String) -> Unit) {
    for (k in Routines.KINDS) MenuItem(routineKindName(k), kindIcon(k)) { onKind(k) }
}

/** All routines: switch them on and off, start, try, skip, edit; new ones by their kind. */
@Composable
fun RoutinesScreen(onBack: () -> Unit, onEdit: (id: Long, kind: String) -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.state.collectAsStateWithLifecycle()
    var deleting by rememberSaveable { mutableStateOf<Long?>(null) }
    val add = { kind: String -> onEdit(0, kind) }

    LightsPage(vm, stringResource(R.string.routines), "lights-routines", onBack, ROUTINES_MS, actions = { AddMenu { KindItems(add) } }) { i ->
        clockWarning(i)
        items(i.routines.filter { it.running != null }, key = { "run${it.id}" }) { r -> RoutineRunningCard(vm, i, r) }
        if (i.routines.isEmpty()) {
            item {
                EmptyText(stringResource(R.string.routines_none)) {
                    val menu = rememberMenu()
                    Box {
                        OutlinedButton(onClick = menu::show) { Text(stringResource(R.string.routine_new)) }
                        Menu(menu) { KindItems(add) }
                    }
                }
            }
        }
        items(i.routines, key = { "r${it.id}" }) { r ->
            RoutineRow(vm, i, r, onEdit = { onEdit(r.id, r.action.kind) }, onDelete = { deleting = r.id })
        }
    }
    deleting?.let { info.value?.routineById(it) }?.let { r -> DeleteRoutine(r, { deleting = null }) { vm.run { deleteRoutine(r.id) } } }
}

@Composable
private fun RoutineRow(vm: LightsModel, i: LightsInfo, r: LightRoutine, onEdit: () -> Unit, onDelete: () -> Unit) {
    val menu = rememberMenu()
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
                if (r.time != null) LightSwitch(r.name, r.enabled) { on -> vm.run { updateRoutine(r.copy(enabled = on)) } }
                MoreMenu(menu) {
                    if (r.running != null) {
                        MenuItem(R.string.action_end, Icons.Filled.Stop) { vm.run { stopRoutine(r.id) } }
                    } else {
                        MenuItem(R.string.routine_start, Icons.Filled.PlayArrow) { vm.run { startRoutine(r.id) } }
                        MenuItem(R.string.routine_try, Icons.Filled.Visibility) { vm.run { startRoutine(r.id, tryIt = true) } }
                    }
                    if (r.enabled && r.next != null) {
                        if (r.skipped) {
                            MenuItem(R.string.routine_unskip, Icons.Filled.EventAvailable) { vm.run { skipRoutine(r.id, false) } }
                        } else {
                            MenuItem(R.string.routine_skip, Icons.Filled.EventBusy) { vm.run { skipRoutine(r.id, true) } }
                        }
                    }
                    MenuItem(R.string.action_edit, Icons.Filled.Edit, onClick = onEdit)
                    MenuItem(R.string.action_delete, Icons.Filled.Delete, onClick = onDelete)
                }
            }
        },
        modifier = Modifier.combinedClickable(onLongClick = menu::show, onClick = onEdit),
    )
}

@Composable
private fun DeleteRoutine(r: LightRoutine, onDismiss: () -> Unit, onDelete: () -> Unit) = ConfirmDialog(
    stringResource(R.string.routine_delete, r.name),
    stringResource(R.string.routine_delete_text),
    stringResource(R.string.action_delete),
    onDismiss,
    onConfirm = onDelete,
)

@StringRes
private fun kindHint(kind: String): Int = when (kind) {
    RoutineAction.WAKE_UP -> R.string.routine_kind_wake_up_hint
    RoutineAction.SLEEP -> R.string.routine_kind_sleep_hint
    RoutineAction.SCENE -> R.string.routine_kind_scene_hint
    RoutineAction.ATMOSPHERE -> R.string.routine_kind_atmosphere_hint
    else -> R.string.routine_kind_off_hint
}

/** Without what the player adds: when it runs next, whether it is running. */
private fun LightRoutine.asSet() = copy(id = 0, next = null, skipped = false, after = null, running = null)

/**
 * A routine to edit ([id]; 0: a new one of [kind]): what it does in which
 * rooms, when, and its options. Trying and starting it save it first.
 */
@Composable
fun RoutineEditor(id: Long, kind: String, onBack: () -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.state.collectAsStateWithLifecycle()
    // Its ID; 0 until the player has it.
    var saved by rememberSaveable { mutableLongStateOf(id) }
    // As it was saved (a new one: as it begins), and as it is now.
    var before by rememberSaveable(stateSaver = routineSaver) { mutableStateOf<LightRoutine?>(null) }
    var draft by rememberSaveable(stateSaver = routineSaver) { mutableStateOf<LightRoutine?>(null) }
    var deleting by rememberSaveable { mutableStateOf(false) }
    val newName = routineKindName(kind)
    val now = info.value
    if (now != null && draft == null) {
        before = if (id == 0L) Routines.template(kind, newName, now) else now.routineById(id)?.asSet()
        draft = before
    }
    val r = draft
    val changed = r != before
    val unsaved = changed || saved == 0L
    val problem = if (now != null && r != null) Routines.problem(r, now) else null

    // Saves what is not saved yet, then does [then] with its ID, or leaves.
    fun save(then: (suspend ApiClient.(Long) -> Any)? = null) {
        if (r == null) return
        if (problem != null) return vm.repo.message(problem)
        if (!unsaved && then == null) return onBack()
        vm.run(after = { if (then == null) onBack() }) {
            var answer: Any = Unit
            if (unsaved) {
                val i = if (saved == 0L) createRoutine(r) else updateRoutine(r.copy(id = saved))
                if (saved == 0L) saved = i.routine ?: 0
                before = r
                answer = i
            }
            then?.invoke(this, saved) ?: answer
        }
    }
    val leave = rememberLeaving(changed, onSave = ::save, onBack = onBack)

    val actions: @Composable RowScope.() -> Unit = {
        if (r != null) TextButton(onClick = { save() }) { Text(stringResource(R.string.action_save)) }
        if (saved != 0L && r != null) MoreMenu { MenuItem(R.string.action_delete, Icons.Filled.Delete) { deleting = true } }
    }
    val title = stringResource(if (saved == 0L) R.string.routine_new else R.string.routine_edit)
    LightsPage(vm, title, "lights-routines", leave, ROUTINES_MS, actions) { i ->
        if (r == null) {
            item { EmptyText(stringResource(R.string.routine_gone)) }
            return@LightsPage
        }
        val set = { n: LightRoutine -> draft = n }
        clockWarning(i)
        i.routineById(saved)?.takeIf { it.running != null }?.let { item(key = "running") { RoutineRunningCard(vm, i, it) } }
        item(key = "name") {
            OutlinedTextField(
                value = r.name,
                onValueChange = { set(r.copy(name = it.take(64))) },
                singleLine = true,
                label = { Text(stringResource(R.string.name_label)) },
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
            )
        }
        item(key = "what") { What(i, r, set) }
        item(key = "when") { When(r, set, next = if (changed) null else i.routineById(saved)) }
        item(key = "after") { Afterwards(r, set) }
        item(key = "start") {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                problem?.let { Text(stringResource(it), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium) }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(enabled = problem == null, onClick = { save { startRoutine(it, tryIt = true) } }) {
                        Text(stringResource(if (unsaved) R.string.routine_save_try else R.string.routine_try))
                    }
                    OutlinedButton(enabled = problem == null, onClick = { save { startRoutine(it) } }) {
                        Text(stringResource(if (unsaved) R.string.routine_save_start else R.string.routine_start))
                    }
                }
                Hint(stringResource(R.string.routine_try_hint), inset = false)
            }
        }
    }
    if (deleting && r != null) DeleteRoutine(r, { deleting = false }) { vm.run(after = { onBack() }) { deleteRoutine(saved) } }
}

/** Chips side by side, on as many lines as they need. */
@Composable
private fun Chips(content: @Composable () -> Unit) {
    FlowRow(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) { content() }
}

@Composable
private fun Label(@StringRes text: Int) {
    Text(stringResource(text), Modifier.padding(horizontal = 16.dp).padding(top = 8.dp), style = MaterialTheme.typography.labelLarge)
}

/** What the routine does, and in which rooms. */
@Composable
private fun What(i: LightsInfo, r: LightRoutine, set: (LightRoutine) -> Unit) {
    val a = r.action
    val scene = a.kind == RoutineAction.SCENE
    Column {
        SectionTitle(stringResource(R.string.routine_what))
        Chips {
            for (k in Routines.KINDS) {
                ChoiceChip(routineKindName(k), a.kind == k) {
                    if (a.kind != k) set(r.copy(action = Routines.action(k), rooms = if (k == RoutineAction.SCENE) r.rooms.take(1) else r.rooms))
                }
            }
        }
        Hint(stringResource(kindHint(a.kind)))

        Label(if (scene) R.string.light_room else R.string.routine_rooms)
        if (i.rooms.isEmpty()) Hint(stringResource(R.string.light_no_rooms))
        Chips {
            for (g in i.rooms) {
                val on = g.id in r.rooms
                ChoiceChip(g.name, on) {
                    when {
                        // A scene belongs to its room.
                        scene -> if (!on) set(r.copy(rooms = listOf(g.id), action = a.copy(scene = null)))
                        on -> set(r.copy(rooms = r.rooms - g.id))
                        else -> set(r.copy(rooms = r.rooms + g.id))
                    }
                }
            }
        }

        when (a.kind) {
            RoutineAction.SCENE -> r.rooms.firstOrNull()?.let(i::group)?.let { g ->
                Label(R.string.light_scenes)
                if (g.scenes.isEmpty()) Hint(stringResource(R.string.light_scenes_none))
                Chips { for (s in g.scenes) ChoiceChip(s.name, a.scene == s.id) { set(r.copy(action = a.copy(scene = s.id))) } }
            }
            RoutineAction.ATMOSPHERE -> {
                Label(R.string.light_atmosphere)
                Chips { for (p in i.palettes) PaletteChip(p, a.palette == p.id) { set(r.copy(action = a.copy(palette = p.id))) } }
            }
            RoutineAction.WAKE_UP, RoutineAction.SLEEP -> Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                WholeSlider(a.minutes ?: 20, 1..Routines.MAX_MINUTES, label = { pluralStringResource(R.plurals.routine_fade_minutes, it, it) }) {
                    set(r.copy(action = a.copy(minutes = it)))
                }
                if (a.kind == RoutineAction.WAKE_UP) WakeUpLight(a) { set(r.copy(action = it)) }
            }
        }
    }
}

/** How a wake-up light begins and ends. */
@Composable
private fun WakeUpLight(a: RoutineAction, set: (RoutineAction) -> Unit) {
    val end = a.brightness ?: 254
    val start = (a.startBrightness ?: 1).coerceAtMost(end)
    WholeSlider(end, 1..254, label = { stringResource(R.string.routine_end_brightness, percent(it)) }) {
        set(a.copy(brightness = it, startBrightness = start.coerceAtMost(it)))
    }
    // From warm (left) to cold: mired falls.
    val ends = Routines.MIRED_WARM + Routines.MIRED_COLD
    val mired = (a.colorTemp ?: 250).coerceIn(Routines.MIRED_COLD, Routines.MIRED_WARM)
    WholeSlider(
        ends - mired,
        Routines.MIRED_COLD..Routines.MIRED_WARM,
        label = { stringResource(R.string.routine_end_white, Routines.kelvin(ends - it)) },
    ) { set(a.copy(colorTemp = ends - it)) }
    WholeSlider(start, 1..minOf(64, end), label = { stringResource(R.string.routine_start_brightness, it) }) { set(a.copy(startBrightness = it)) }
    Hint(stringResource(R.string.routine_start_brightness_hint), inset = false)
}

/** What is asked for in a dialog. */
private enum class Picking { TIME, DATE }

/** When it runs: on weekdays, once on a date, or only by hand; [next]: the routine as the player has it, for its next run. */
@Composable
private fun When(r: LightRoutine, set: (LightRoutine) -> Unit, next: LightRoutine?) {
    var picking by rememberSaveable { mutableStateOf<Picking?>(null) }
    val time = r.time
    val once = time != null && r.date != null
    Column {
        SectionTitle(stringResource(R.string.routine_when))
        Chips {
            ChoiceChip(stringResource(R.string.routine_when_days), time != null && !once) {
                set(r.copy(time = time ?: DEFAULT_TIME, date = null, days = r.days.ifEmpty { Routines.ALL_DAYS }))
            }
            ChoiceChip(stringResource(R.string.routine_when_once), once) {
                set(r.copy(time = time ?: DEFAULT_TIME, date = r.date ?: LocalDate.now().plusDays(1).toString()))
            }
            ChoiceChip(stringResource(R.string.routine_by_hand), time == null) { set(r.copy(time = null, date = null)) }
        }
        if (time == null) {
            Hint(stringResource(R.string.routine_by_hand_hint))
            return@Column
        }
        Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { picking = Picking.TIME }) { Text(timeText(time)) }
            if (once) {
                OutlinedButton(onClick = { picking = Picking.DATE }) {
                    Text(weekday(dateOf(r).atStartOfDay(ZoneId.systemDefault()).toEpochSecond()))
                }
            }
        }
        if (!once) {
            val locale = LocalLocale.current.platformLocale
            Chips {
                for (d in Routines.ALL_DAYS) {
                    ChoiceChip(DayOfWeek.of(d).getDisplayName(TextStyle.SHORT, locale), d in r.days) {
                        set(r.copy(days = if (d in r.days) r.days - d else (r.days + d).sorted()))
                    }
                }
            }
        }
        if (r.fades) {
            val m = r.action.minutes ?: 20
            Hint(
                if (r.action.kind == RoutineAction.WAKE_UP) {
                    pluralStringResource(R.plurals.routine_wake_up_when, m, m, timeText(time))
                } else {
                    pluralStringResource(R.plurals.routine_sleep_when, m, timeText(time), m)
                },
            )
        }
        next?.let { routineNext(it) }?.let {
            Text(it, Modifier.padding(horizontal = 16.dp), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.bodyMedium)
        }
        SwitchSetting(stringResource(R.string.routine_only_if_off), r.onlyIfOff, stringResource(R.string.routine_only_if_off_hint)) {
            set(r.copy(onlyIfOff = it))
        }
        SwitchSetting(stringResource(R.string.routine_enabled), r.enabled) { set(r.copy(enabled = it)) }
    }
    when (picking) {
        Picking.TIME -> TimeDialog(time ?: DEFAULT_TIME, { picking = null }) { set(r.copy(time = it)) }
        Picking.DATE -> DateDialog(dateOf(r), { picking = null }) { set(r.copy(date = it.toString())) }
        null -> {}
    }
}

/** Whether the rooms go off some time after it. */
@Composable
private fun Afterwards(r: LightRoutine, set: (LightRoutine) -> Unit) {
    Column {
        SwitchSetting(stringResource(R.string.routine_off_after), r.offAfter != null, stringResource(R.string.routine_off_after_hint)) {
            set(r.copy(offAfter = if (it) 60 else null))
        }
        r.offAfter?.let { off ->
            Column(Modifier.padding(horizontal = 16.dp)) {
                WholeSlider(off, 5..Routines.MAX_OFF_AFTER, step = 5, label = { pluralStringResource(R.plurals.routine_off_after_minutes, it, it) }) {
                    set(r.copy(offAfter = it))
                }
            }
        }
    }
}

/** The time a routine gets that had none. */
private const val DEFAULT_TIME = "07:00"

/** The day a routine that runs once does. */
private fun dateOf(r: LightRoutine): LocalDate = r.date?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: LocalDate.now()

/** Asks for a time, "HH:MM". */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TimeDialog(time: String, onDismiss: () -> Unit, onOk: (String) -> Unit) {
    val (h, m) = time.split(':').map { it.toIntOrNull() ?: 0 }
    val state = rememberTimePickerState(initialHour = h, initialMinute = m, is24Hour = android.text.format.DateFormat.is24HourFormat(LocalContext.current))
    AlertDialog(
        onDismissRequest = onDismiss,
        text = { TimePicker(state) },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onOk("%02d:%02d".format(Locale.ROOT, state.hour, state.minute))
            }) { Text(stringResource(R.string.action_ok)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** Asks for a date from today on. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DateDialog(date: LocalDate, onDismiss: () -> Unit, onOk: (LocalDate) -> Unit) {
    val today = LocalDate.now()
    // The picker counts in UTC days.
    fun day(ms: Long) = Instant.ofEpochMilli(ms).atZone(ZoneOffset.UTC).toLocalDate()
    val state = rememberDatePickerState(
        initialSelectedDateMillis = date.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli(),
        selectableDates = object : SelectableDates {
            override fun isSelectableDate(utcTimeMillis: Long) = !day(utcTimeMillis).isBefore(today)
        },
    )
    DatePickerDialog(
        onDismissRequest = onDismiss,
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                state.selectedDateMillis?.let { onOk(day(it)) }
            }) { Text(stringResource(R.string.action_ok)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    ) { DatePicker(state) }
}

/** Brightness 1–254 as a percentage. */
private fun percent(b: Int): Int = (b * 100f / 254f).roundToInt().coerceAtLeast(1)
