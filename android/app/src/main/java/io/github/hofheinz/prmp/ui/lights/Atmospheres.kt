package io.github.hofheinz.prmp.ui.lights

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Restore
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.AtmosphereSpeed
import io.github.hofheinz.prmp.api.LightGroup
import io.github.hofheinz.prmp.api.LightPalette
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.ui.components.ChoiceChip
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LiveSlider
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.MultiChoiceDialog
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SendError
import io.github.hofheinz.prmp.ui.components.rememberMenu
import io.github.hofheinz.prmp.ui.components.rememberSending
import kotlin.math.roundToInt

/** How many colours a palette has (as the player allows). */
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
    val tenths = (s * 10).roundToInt()
    val n = if (tenths < 100 && tenths % 10 != 0) String.format(LocalConfiguration.current.locales[0], "%.1f", s) else s.roundToInt().toString()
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
 * with how often each light changes.
 */
@Composable
private fun SpeedSlider(speed: Float, onSet: (Float) -> Unit) {
    LiveSlider(speed, { onSet((it * 1000f).roundToInt() / 1000f) }, name = stringResource(R.string.light_speed)) { v ->
        Ends(stringResource(R.string.light_speed), speedText(v), MaterialTheme.typography.labelMedium)
    }
    Ends(stringResource(R.string.light_speed_very_slow), stringResource(R.string.light_speed_very_fast), MaterialTheme.typography.labelSmall)
}

/** Two short texts at either end of a slider. */
@Composable
private fun Ends(start: String, end: String, style: TextStyle) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(start, style = style)
        Text(end, style = style, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** How far the lights dim in between, from not at all to fully. */
@Composable
private fun DepthSlider(depth: Float, onSet: (Float) -> Unit) {
    val name = stringResource(R.string.light_depth)
    LiveSlider(depth, onSet, name = name) { Text(name, style = MaterialTheme.typography.labelMedium) }
}

/**
 * A room's atmosphere: the palettes to start one with, and while one runs,
 * its speed, brightness and breathing, and ending it.
 */
@Composable
fun AtmosphereSection(vm: LightsModel, i: LightsInfo, g: LightGroup, onPalettes: () -> Unit) {
    val a = g.atmosphere
    var shortcuts by rememberSaveable { mutableStateOf(false) }
    SectionTitle(stringResource(R.string.light_atmosphere))
    Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        val text = when {
            a == null -> stringResource(R.string.light_atmosphere_hint)
            a.paused -> stringResource(R.string.light_atmosphere_paused, i.paletteName(a.palette, a.name))
            else -> stringResource(R.string.light_atmosphere_running, i.paletteName(a.palette, a.name))
        }
        Hint(text, inset = false)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            // Each palette comes with its own speed and levels.
            for (p in i.palettes) PaletteChip(p, a?.palette == p.id) { vm.run { startAtmosphere(g.id, p.id) } }
        }
        if (a != null) {
            SpeedSlider(a.speed) { vm.run { startAtmosphere(g.id, a.palette, it, a.brightness, a.depth) } }
            WholeSlider(a.brightness, 1..254, label = { stringResource(R.string.light_brightness) }) {
                vm.run { startAtmosphere(g.id, a.palette, a.speed, it, a.depth) }
            }
            DepthSlider(a.depth) { vm.run { startAtmosphere(g.id, a.palette, a.speed, a.brightness, it) } }
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (a != null) OutlinedButton(onClick = { vm.run { stopAtmosphere(g.id) } }) { Text(stringResource(R.string.light_atmosphere_stop)) }
            TextButton(onClick = { shortcuts = true }) { Text(stringResource(R.string.light_shortcuts)) }
            TextButton(onClick = onPalettes) { Text(stringResource(R.string.light_palettes)) }
        }
    }
    if (shortcuts) {
        val names = i.palettes.associate { it.id to paletteName(it) }
        MultiChoiceDialog(
            stringResource(R.string.light_shortcuts_title),
            i.palettes,
            selected = g.shortcuts.toSet(),
            key = { it.id },
            label = { names.getValue(it.id) },
            onDismiss = { shortcuts = false },
        ) { ids -> vm.run { setAtmosphereShortcuts(g.id, ids) } }
    }
}

/** A palette to tap; the one of the atmosphere running has a tick. */
@Composable
fun PaletteChip(p: LightPalette, selected: Boolean, onClick: () -> Unit) =
    ChoiceChip(paletteName(p), selected, leading = { PaletteDots(p.colors.take(3), 14.dp) }, onClick = onClick)

/**
 * The atmospheres a room offers next to its scenes on the Lights tab, and
 * the one running if it is not among them. A tap starts one; on the
 * running one, it ends it.
 */
@Composable
fun AtmosphereChips(vm: LightsModel, i: LightsInfo, g: LightGroup) {
    val running = g.atmosphere?.palette
    for (p in (g.shortcuts + listOfNotNull(running)).distinct().mapNotNull(i::palette)) {
        val on = p.id == running
        PaletteChip(p, on) { vm.run { if (on) stopAtmosphere(g.id) else startAtmosphere(g.id, p.id) } }
    }
}

/** A palette in the editor: [base] to change it or, with [copy], to begin with; without one a new palette. */
private fun editing(base: LightPalette?, copy: Boolean = false): String = (if (copy) "+" else "=") + base?.id.orEmpty()

/**
 * The palettes, those prmp comes with and the user's own: added, changed,
 * renamed and deleted alike; the built-in ones can be restored.
 */
@Composable
fun AtmospheresScreen(onBack: () -> Unit) {
    val vm: LightsModel = viewModel()
    val info by vm.info.state.collectAsStateWithLifecycle()
    // As [editing] says it; null: the editor is closed.
    var edited by rememberSaveable { mutableStateOf<String?>(null) }
    var deleting by rememberSaveable { mutableStateOf<String?>(null) }
    var restoring by rememberSaveable { mutableStateOf(false) }

    val actions: @Composable RowScope.() -> Unit = {
        IconButton(onClick = { edited = editing(null) }) { Icon(Icons.Filled.Add, stringResource(R.string.light_palette_new)) }
        MoreMenu { MenuItem(R.string.light_palettes_restore, Icons.Filled.Restore) { restoring = true } }
    }
    LightsPage(vm, stringResource(R.string.light_atmospheres), "lights-atmospheres", onBack, actions = actions) { i ->
        if (i.palettes.isEmpty()) {
            item {
                EmptyText(stringResource(R.string.light_atmospheres_hint)) {
                    OutlinedButton(onClick = { edited = editing(null) }) { Text(stringResource(R.string.light_palette_new)) }
                }
            }
        } else {
            item { Hint(stringResource(R.string.light_atmospheres_hint)) }
        }
        items(i.palettes, key = { it.id }) { p ->
            val menu = rememberMenu()
            val rooms = i.rooms.filter { it.atmosphere?.palette == p.id }.joinToString(", ") { it.name }
            val facts = listOfNotNull(
                when {
                    p.builtin && p.changed -> stringResource(R.string.light_palette_builtin_changed)
                    p.builtin -> stringResource(R.string.light_palette_builtin)
                    else -> null
                },
                speedText(p.speed),
                rooms.ifEmpty { null }?.let { stringResource(R.string.light_palette_running_in, it) },
            )
            ListItem(
                // As wide as six dots, so that the names stand in one line.
                leadingContent = { Box(Modifier.widthIn(min = 102.dp)) { PaletteDots(p.colors, 22.dp) } },
                headlineContent = { Text(paletteName(p)) },
                supportingContent = { Text(facts.joinToString(" · ")) },
                trailingContent = {
                    MoreMenu(menu) {
                        MenuItem(R.string.action_edit, Icons.Filled.Edit) { edited = editing(p) }
                        MenuItem(R.string.light_palette_copy, Icons.Filled.ContentCopy) { edited = editing(p, copy = true) }
                        if (p.builtin && p.changed) MenuItem(R.string.light_palette_restore, Icons.Filled.Restore) { vm.run { restorePalettes(p.id) } }
                        MenuItem(R.string.action_delete, Icons.Filled.Delete) { deleting = p.id }
                    }
                },
                modifier = Modifier.combinedClickable(onLongClick = menu::show) { edited = editing(p) },
            )
        }
    }

    val i = info.value ?: return
    edited?.let { e ->
        val base = i.palette(e.drop(1))
        val copy = e.startsWith("+")
        val name = when {
            base == null -> ""
            copy -> stringResource(R.string.light_palette_copy_name, paletteName(base))
            else -> paletteName(base)
        }
        PaletteEditor(base, base != null && !copy, name, onDismiss = { edited = null }) { p ->
            vm.info.show(
                if (base == null || copy) {
                    createPalette(p.name, p.colors, p.speed, p.brightness, p.depth)
                } else {
                    // A built-in palette's name as the app shows it is not sent: it stays translated.
                    updatePalette(base.id, p.name.takeIf { it != name }, p.colors, p.speed, p.brightness, p.depth)
                },
            )
        }
    }
    deleting?.let(i::palette)?.let { p ->
        ConfirmDialog(
            stringResource(R.string.light_palette_delete, paletteName(p)),
            stringResource(if (p.builtin) R.string.light_palette_delete_builtin_text else R.string.light_palette_delete_text),
            stringResource(R.string.action_delete),
            { deleting = null },
        ) { vm.run { deletePalette(p.id) } }
    }
    if (restoring) {
        ConfirmDialog(
            stringResource(R.string.light_palettes_restore_title),
            stringResource(R.string.light_palettes_restore_text),
            stringResource(R.string.light_palettes_restore_do),
            { restoring = false },
        ) { vm.run { restorePalettes() } }
    }
}

/** Name, colours, speed, brightness and breathing of a palette ([name] and [base] to begin with); [onSave] sends it. */
@Composable
private fun PaletteEditor(
    base: LightPalette?,
    exists: Boolean,
    name: String,
    onDismiss: () -> Unit,
    onSave: suspend ApiClient.(LightPalette) -> Unit,
) {
    var typed by rememberSaveable { mutableStateOf(name) }
    var colors by rememberSaveable { mutableStateOf(base?.colors ?: listOf("#2e7d32", "#00897b", "#c0ca33")) }
    var speed by rememberSaveable { mutableFloatStateOf(base?.speed ?: AtmosphereSpeed.MEDIUM) }
    var brightness by rememberSaveable { mutableIntStateOf(base?.brightness ?: 170) }
    var depth by rememberSaveable { mutableFloatStateOf(base?.depth ?: 0.5f) }
    // The colour being picked: its place among them.
    var picking by rememberSaveable { mutableStateOf<Int?>(null) }
    val sending = rememberSending()

    AlertDialog(
        onDismissRequest = onDismiss,
        // A tap beside it must not lose what was set.
        properties = DialogProperties(dismissOnClickOutside = false),
        title = { Text(stringResource(if (exists) R.string.light_palette_edit else R.string.light_palette_new)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = typed,
                    onValueChange = { typed = it.take(64) },
                    singleLine = true,
                    label = { Text(stringResource(R.string.name_label)) },
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(stringResource(R.string.light_palette_colours, MIN_COLORS, MAX_COLORS), style = MaterialTheme.typography.labelMedium)
                FlowRow {
                    colors.forEachIndexed { n, c -> ColorButton(c, stringResource(colorName(c))) { picking = n } }
                    if (colors.size < MAX_COLORS) {
                        IconButton(onClick = {
                            colors = colors + FIRST_COLOR
                            picking = colors.lastIndex
                        }) { Icon(Icons.Filled.Add, stringResource(R.string.light_palette_add_colour)) }
                    }
                }
                SpeedSlider(speed) { speed = it }
                WholeSlider(brightness, 1..254, label = { stringResource(R.string.light_brightness) }) { brightness = it }
                DepthSlider(depth) { depth = it }
                SendError(sending)
            }
        },
        confirmButton = {
            TextButton(enabled = typed.isNotBlank() && !sending.busy, onClick = {
                val p = LightPalette("", typed.trim(), colors, speed, brightness, depth)
                sending.send(onDismiss) { onSave(p) }
            }) { Text(stringResource(R.string.action_save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
    picking?.let { n ->
        ColorDialog(
            title = stringResource(R.string.light_colour),
            current = colors.getOrNull(n),
            onDismiss = { picking = null },
            onColor = { hex -> colors = colors.mapIndexed { k, c -> if (k == n) hex else c } },
            onRemove = if (colors.size <= MIN_COLORS) {
                null
            } else {
                {
                    picking = null
                    colors = colors.filterIndexed { k, _ -> k != n }
                }
            },
        )
    }
}
