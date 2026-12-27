package io.github.hofheinz.prmp.ui.lights

import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.AssistChipDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AtmosphereSpeed
import io.github.hofheinz.prmp.api.LightGroup
import io.github.hofheinz.prmp.api.LightPalette
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.help.HelpAction
import kotlin.math.roundToInt

/** Colours per palette (as the player allows). */
private const val MIN_COLORS = 2
private const val MAX_COLORS = 8

/** The app's name for a built-in palette (by its fixed ID), null for the user's own. */
@StringRes
private fun builtinPaletteName(id: String): Int? = when (id) {
    "jungle" -> R.string.palette_jungle
    "desert" -> R.string.palette_desert
    "ocean" -> R.string.palette_ocean
    "sunset" -> R.string.palette_sunset
    "fire" -> R.string.palette_fire
    "aurora" -> R.string.palette_aurora
    else -> null
}

/** The app's name for [p]: a built-in palette the user has not renamed in the app's language, else its own name. */
@StringRes
fun paletteNameRes(p: LightPalette): Int? = if (p.builtin && !p.renamed) builtinPaletteName(p.id) else null

@Composable
fun paletteName(p: LightPalette): String = paletteNameRes(p)?.let { stringResource(it) } ?: p.name

/** The name of the palette [id] (a running atmosphere's), [fallback] if it is gone. */
@Composable
fun LightsInfo.paletteName(id: String, fallback: String?): String = palette(id)?.let { paletteName(it) } ?: fallback ?: id

/** "every 10 s": how often each light changes at [speed]. */
@Composable
private fun speedText(speed: Float): String {
    val s = AtmosphereSpeed.period(speed)
    val n = if (s < 9.95) String.format(LocalConfiguration.current.locales[0], "%.1f", s) else s.roundToInt().toString()
    return stringResource(R.string.light_speed_every, n)
}

/** A palette's colours as small overlapping dots. */
@Composable
fun PaletteDots(colors: List<String>, size: Dp = 18.dp) {
    Row(horizontalArrangement = Arrangement.spacedBy((-6).dp)) {
        colors.forEach { c ->
            Box(Modifier.size(size).clip(CircleShape).background(hexColor(c) ?: Color.Gray).border(1.dp, MaterialTheme.colorScheme.surface, CircleShape))
        }
    }
}

/**
 * The speed from very slow to very fast (as fast as the lights keep up),
 * with how often each light changes; reported when released.
 */
@Composable
private fun SpeedSlider(speed: Float, onSet: (Float) -> Unit) {
    var v by remember(speed) { mutableFloatStateOf(speed.coerceIn(0f, 1f)) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(stringResource(R.string.light_speed), style = MaterialTheme.typography.labelMedium)
        Spacer(Modifier.weight(1f))
        Text(speedText(v), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
    Slider(value = v, onValueChange = { v = it }, onValueChangeFinished = { onSet((v * 1000f).roundToInt() / 1000f) }, valueRange = 0f..1f)
    Row {
        Text(stringResource(R.string.light_speed_very_slow), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.weight(1f))
        Text(stringResource(R.string.light_speed_very_fast), style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** A 0–1 or 1–254 slider with a label, reported when released. */
@Composable
private fun LabelledSlider(label: String, value: Float, range: ClosedFloatingPointRange<Float>, onSet: (Float) -> Unit) {
    var v by remember(value) { mutableFloatStateOf(value.coerceIn(range.start, range.endInclusive)) }
    Text(label, style = MaterialTheme.typography.labelMedium)
    Slider(value = v, onValueChange = { v = it }, onValueChangeFinished = { onSet(v) }, valueRange = range)
}

/**
 * A room's atmosphere: the palettes to start one with, and while one runs,
 * its speed, brightness and breathing, and stopping it.
 */
@Composable
fun AtmosphereSection(vm: LightsModel, i: LightsInfo, g: LightGroup, onPalettes: () -> Unit) {
    val a = g.atmosphere
    var shortcuts by rememberSaveable { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        SectionTitle(stringResource(R.string.light_atmosphere))
        val name = a?.let { i.paletteName(it.palette, it.name) }
        when {
            a == null -> Hint(stringResource(R.string.light_atmosphere_hint))
            a.paused -> Hint(stringResource(R.string.light_atmosphere_paused, name.orEmpty()))
            else -> Hint(stringResource(R.string.light_atmosphere_running, name.orEmpty()))
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            i.palettes.forEach { p ->
                FilterChip(
                    selected = a?.palette == p.id,
                    // Each palette comes with its own speed and levels.
                    onClick = { vm.run { startAtmosphere(g.id, p.id) } },
                    leadingIcon = { PaletteDots(p.colors.take(3), 14.dp) },
                    label = { Text(paletteName(p), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                )
            }
        }
        if (a != null) {
            SpeedSlider(a.speed) { s -> vm.run { startAtmosphere(g.id, a.palette, s, a.brightness, a.depth) } }
            LabelledSlider(stringResource(R.string.light_brightness), a.brightness.toFloat(), 1f..254f) { b ->
                vm.run { startAtmosphere(g.id, a.palette, a.speed, b.roundToInt(), a.depth) }
            }
            LabelledSlider(stringResource(R.string.light_depth), a.depth, 0f..1f) { d ->
                vm.run { startAtmosphere(g.id, a.palette, a.speed, a.brightness, d) }
            }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (a != null) OutlinedButton(onClick = { vm.run { stopAtmosphere(g.id) } }) { Text(stringResource(R.string.light_atmosphere_stop)) }
            TextButton(onClick = { shortcuts = true }) { Text(stringResource(R.string.light_shortcuts)) }
            TextButton(onClick = onPalettes) { Text(stringResource(R.string.light_palettes)) }
        }
    }
    if (shortcuts) ShortcutsDialog(i, g, onDismiss = { shortcuts = false }) { ids -> vm.run { setAtmosphereShortcuts(g.id, ids) } }
}

/** Choose the atmospheres a room offers next to its scenes on the rooms overview. */
@Composable
private fun ShortcutsDialog(i: LightsInfo, g: LightGroup, onDismiss: () -> Unit, onOk: (List<String>) -> Unit) {
    val chosen = remember { mutableStateListOf<String>().apply { addAll(g.shortcuts) } }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.light_shortcuts_title)) },
        text = {
            Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState())) {
                Hint(stringResource(R.string.light_shortcuts_hint))
                i.palettes.forEach { p ->
                    Row(
                        Modifier.fillMaxWidth().clickable { if (p.id in chosen) chosen.remove(p.id) else chosen.add(p.id) },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Checkbox(checked = p.id in chosen, onCheckedChange = null, modifier = Modifier.padding(8.dp))
                        PaletteDots(p.colors.take(4), 14.dp)
                        Text(paletteName(p), Modifier.padding(start = 12.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        },
        // In the palettes' order.
        confirmButton = { TextButton(onClick = { onOk(i.palettes.map { it.id }.filter { it in chosen }); onDismiss() }) { Text(stringResource(R.string.action_ok)) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/**
 * A room's atmosphere shortcuts for the rooms overview: the palettes it
 * offers, and the running one if it is not among them (to stop it there).
 * A tap starts one; on the running one, stops it.
 */
@Composable
fun AtmosphereChips(vm: LightsModel, i: LightsInfo, g: LightGroup) {
    val running = g.atmosphere?.palette
    val ids = g.shortcuts + listOfNotNull(running?.takeIf { it !in g.shortcuts })
    ids.forEach { id ->
        val p = i.palette(id) ?: return@forEach
        val on = running == id
        AssistChip(
            onClick = { vm.run { if (on) stopAtmosphere(g.id) else startAtmosphere(g.id, id) } },
            leadingIcon = { PaletteDots(p.colors.take(3), 14.dp) },
            label = { Text(paletteName(p), maxLines = 1, overflow = TextOverflow.Ellipsis) },
            border = if (on) BorderStroke(2.dp, MaterialTheme.colorScheme.primary) else AssistChipDefaults.assistChipBorder(enabled = true),
        )
    }
}

/**
 * The palettes, those prmp comes with and the user's own: added, changed,
 * renamed and deleted alike; the built-in ones can be restored.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AtmospheresScreen(onBack: () -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.collectAsStateWithLifecycle()
    PollLights(vm, everyMs = 5000)
    // null: closed; "": a new palette; otherwise the ID to edit; "copy:ID" to start from another.
    var editing by rememberSaveable { mutableStateOf<String?>(null) }
    var deleting by rememberSaveable { mutableStateOf<String?>(null) }
    var menu by rememberSaveable { mutableStateOf<String?>(null) }
    var topMenu by rememberSaveable { mutableStateOf(false) }
    var restoring by rememberSaveable { mutableStateOf(false) }

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.light_atmospheres)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                IconButton(onClick = { editing = "" }) { Icon(Icons.Filled.Add, stringResource(R.string.light_palette_new)) }
                HelpAction("lights-atmospheres")
                IconButton(onClick = { topMenu = true }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                DropdownMenu(expanded = topMenu, onDismissRequest = { topMenu = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.light_palettes_restore)) }, onClick = { topMenu = false; restoring = true })
                }
            },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val i = info
            if (i == null) {
                CircularProgressIndicator(Modifier.padding(32.dp))
                return@Box
            }
            LazyColumn(Modifier.widthIn(max = 840.dp).fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                item { Hint(stringResource(R.string.light_atmospheres_hint)) }
                items(i.palettes, key = { it.id }) { p ->
                    val rooms = i.rooms.filter { it.atmosphere?.palette == p.id }.map { it.name }
                    ListItem(
                        leadingContent = { PaletteDots(p.colors, 22.dp) },
                        headlineContent = { Text(paletteName(p)) },
                        supportingContent = {
                            Text(
                                listOfNotNull(
                                    when {
                                        p.builtin && p.changed -> stringResource(R.string.light_palette_builtin_changed)
                                        p.builtin -> stringResource(R.string.light_palette_builtin)
                                        else -> null
                                    },
                                    speedText(p.speed),
                                    rooms.takeIf { it.isNotEmpty() }?.let { stringResource(R.string.light_palette_running_in, it.joinToString(", ")) },
                                ).joinToString(" · "),
                            )
                        },
                        trailingContent = {
                            Box {
                                IconButton(onClick = { menu = p.id }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                                DropdownMenu(expanded = menu == p.id, onDismissRequest = { menu = null }) {
                                    DropdownMenuItem(text = { Text(stringResource(R.string.light_palette_edit)) }, onClick = { menu = null; editing = p.id })
                                    DropdownMenuItem(text = { Text(stringResource(R.string.light_palette_copy)) }, onClick = { menu = null; editing = "copy:${p.id}" })
                                    if (p.builtin && p.changed) {
                                        DropdownMenuItem(
                                            text = { Text(stringResource(R.string.light_palette_restore)) },
                                            onClick = { menu = null; vm.run { restorePalettes(p.id) } },
                                        )
                                    }
                                    DropdownMenuItem(text = { Text(stringResource(R.string.action_delete)) }, onClick = { menu = null; deleting = p.id })
                                }
                            }
                        },
                        modifier = Modifier.clickable { editing = p.id },
                    )
                }
                item {
                    OutlinedButton(onClick = { editing = "" }, modifier = Modifier.padding(top = 8.dp)) { Text(stringResource(R.string.light_palette_new)) }
                }
            }
        }
    }

    val i = info
    val e = editing
    if (i != null && e != null) {
        val copy = e.startsWith("copy:")
        val base = i.palette(e.removePrefix("copy:"))
        val title = stringResource(if (e.isEmpty() || copy) R.string.light_palette_new else R.string.light_palette_edit)
        val initialName = when {
            base == null -> ""
            copy -> stringResource(R.string.light_palette_copy_name, paletteName(base))
            else -> paletteName(base)
        }
        PaletteEditor(title, base, initialName, onDismiss = { editing = null }) { name, colors, speed, brightness, depth ->
            if (copy || base == null) {
                vm.run { createPalette(name, colors, speed, brightness, depth) }
            } else {
                // A built-in palette's name as the app shows it is kept as it is (still translated).
                vm.run { updatePalette(base.id, name.takeIf { it != initialName }, colors, speed, brightness, depth) }
            }
        }
    }
    val d = deleting
    if (i != null && d != null) {
        val p = i.palette(d)
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(stringResource(R.string.light_palette_delete, p?.let { paletteName(it) } ?: d)) },
            text = { Text(stringResource(if (p?.builtin == true) R.string.light_palette_delete_builtin_text else R.string.light_palette_delete_text)) },
            confirmButton = { TextButton(onClick = { deleting = null; vm.run { deletePalette(d) } }) { Text(stringResource(R.string.action_delete)) } },
            dismissButton = { TextButton(onClick = { deleting = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    if (restoring) {
        AlertDialog(
            onDismissRequest = { restoring = false },
            title = { Text(stringResource(R.string.light_palettes_restore)) },
            text = { Text(stringResource(R.string.light_palettes_restore_text)) },
            confirmButton = { TextButton(onClick = { restoring = false; vm.run { restorePalettes() } }) { Text(stringResource(R.string.action_ok)) } },
            dismissButton = { TextButton(onClick = { restoring = false }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

/** Name, colours (each with the colour picker), speed, brightness and breathing of a palette. */
@Composable
private fun PaletteEditor(
    title: String,
    base: LightPalette?,
    initialName: String,
    onDismiss: () -> Unit,
    onSave: (name: String, colors: List<String>, speed: Float, brightness: Int, depth: Float) -> Unit,
) {
    var name by rememberSaveable { mutableStateOf(initialName) }
    val colors = remember { mutableStateListOf<String>().apply { addAll(base?.colors ?: listOf("#2e7d32", "#00897b", "#c0ca33")) } }
    var speed by rememberSaveable { mutableFloatStateOf(base?.speed ?: AtmosphereSpeed.MEDIUM) }
    var brightness by rememberSaveable { mutableIntStateOf(base?.brightness ?: 170) }
    var depth by rememberSaveable { mutableFloatStateOf(base?.depth ?: 0.5f) }
    // The colour being picked (an index; colors.size: a new one).
    var picking by remember { mutableStateOf<Int?>(null) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(Modifier.heightIn(max = 520.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(value = name, onValueChange = { name = it.take(64) }, singleLine = true, label = { Text(stringResource(R.string.light_name)) })
                Text(stringResource(R.string.light_palette_colours, MIN_COLORS, MAX_COLORS), style = MaterialTheme.typography.labelMedium)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    colors.forEachIndexed { n, c ->
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            Box(
                                Modifier.size(40.dp).clip(CircleShape).background(hexColor(c) ?: Color.Gray)
                                    .border(1.dp, MaterialTheme.colorScheme.outline, CircleShape)
                                    .clickable { picking = n },
                            )
                            IconButton(onClick = { colors.removeAt(n) }, enabled = colors.size > MIN_COLORS, modifier = Modifier.size(28.dp)) {
                                Icon(Icons.Filled.Close, stringResource(R.string.light_palette_remove_colour), Modifier.size(16.dp))
                            }
                        }
                    }
                    if (colors.size < MAX_COLORS) {
                        Box(
                            Modifier.size(40.dp).clip(CircleShape).border(1.dp, MaterialTheme.colorScheme.outline, CircleShape).clickable { picking = colors.size },
                            contentAlignment = Alignment.Center,
                        ) { Icon(Icons.Filled.Add, stringResource(R.string.light_palette_add_colour)) }
                    }
                }
                SpeedSlider(speed) { speed = it }
                LabelledSlider(stringResource(R.string.light_brightness), brightness.toFloat(), 1f..254f) { brightness = it.roundToInt() }
                LabelledSlider(stringResource(R.string.light_depth), depth, 0f..1f) { depth = it }
            }
        },
        confirmButton = {
            TextButton(
                enabled = name.isNotBlank() && colors.size in MIN_COLORS..MAX_COLORS,
                onClick = { onSave(name.trim(), colors.toList(), speed, brightness, depth); onDismiss() },
            ) { Text(stringResource(R.string.action_save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
    val p = picking
    if (p != null) {
        ColorDialog(
            title = stringResource(R.string.light_colour),
            color = true,
            ctRange = null,
            current = colors.getOrNull(p) ?: "#ff8c00",
            currentCt = null,
            onDismiss = { picking = null },
            onColor = { hex -> if (p < colors.size) colors[p] = hex else if (colors.size < MAX_COLORS) { colors.add(hex); picking = colors.size - 1 } },
            onTemp = {},
        )
    }
}
