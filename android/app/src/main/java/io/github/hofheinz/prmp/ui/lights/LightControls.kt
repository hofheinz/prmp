package io.github.hofheinz.prmp.ui.lights

import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Palette
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.LightDevice
import io.github.hofheinz.prmp.ui.components.ChoiceChip
import io.github.hofheinz.prmp.ui.components.LiveSlider
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.label
import kotlin.math.roundToInt

/** `#rrggbb` as a colour. */
fun hexColor(hex: String?): Color? = hex?.removePrefix("#")?.toLongOrNull(16)?.let { Color(0xFF000000 or it) }

private fun Color.toHex(): String = "#%02x%02x%02x".format((red * 255).roundToInt(), (green * 255).roundToInt(), (blue * 255).roundToInt())

/** Hue (0–360) and saturation (0–1) of a colour. */
internal fun Color.hueAndSaturation(): Pair<Float, Float> {
    val most = maxOf(red, green, blue)
    val range = most - minOf(red, green, blue)
    val sixth = when {
        range == 0f -> 0f
        most == red -> ((green - blue) / range).mod(6f)
        most == green -> (blue - red) / range + 2
        else -> (red - green) / range + 4
    }
    return 60 * sixth to if (most == 0f) 0f else range / most
}

/** What a colour is called, for TalkBack. */
@StringRes
internal fun colorName(hex: String): Int {
    val (hue, saturation) = (hexColor(hex) ?: Color.White).hueAndSaturation()
    return when {
        saturation < 0.15f -> R.string.light_white
        hue < 15 || hue >= 345 -> R.string.colour_red
        hue < 45 -> R.string.palette_orange
        hue < 70 -> R.string.colour_yellow
        hue < 160 -> R.string.palette_green
        hue < 195 -> R.string.colour_turquoise
        hue < 255 -> R.string.palette_blue
        hue < 290 -> R.string.palette_violet
        else -> R.string.colour_pink
    }
}

/** The colour a new colour of a palette begins with. */
internal const val FIRST_COLOR = "#ff8c00"

private val SWATCHES = listOf("#ff2a00", FIRST_COLOR, "#ffd000", "#7cff00", "#00ff88", "#00d0ff", "#0040ff", "#8a00ff", "#ff00c8", "#ff4d6d")

/** Whether the player takes [name] for a light, room, group or scene. */
internal fun isLightName(name: String): Boolean = name.length in 1..64 && name.none { it in "/+#" } && !name.startsWith("0x")

/** Asks for the name of a light, room, group or scene. */
@Composable
fun LightNameDialog(title: String, initial: String = "", onDismiss: () -> Unit, onOk: (String) -> Unit) =
    NameDialog(title, initial, max = 64, valid = ::isLightName, onDismiss = onDismiss, onOk = onOk)

/** "IKEA · TRADFRI bulb E27": what a device is. */
val LightDevice.about: String get() = listOfNotNull(vendor, description ?: model).joinToString(" · ")

/** A dot in the light's current colour (grey when off). */
@Composable
fun ColorDot(hex: String?, on: Boolean) {
    val c = if (on) hexColor(hex) ?: Color(0xFFFFC27A) else MaterialTheme.colorScheme.surfaceVariant
    Box(Modifier.size(28.dp).clip(CircleShape).background(c).border(1.dp, MaterialTheme.colorScheme.outline, CircleShape))
}

/** A colour to tap; [name] is for TalkBack. */
@Composable
fun ColorButton(hex: String, name: String, onClick: () -> Unit) {
    Box(
        Modifier.size(48.dp).clip(CircleShape).clickable(role = Role.Button, onClick = onClick).semantics { contentDescription = name },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.size(38.dp).clip(CircleShape).background(hexColor(hex) ?: Color.Gray).border(1.dp, MaterialTheme.colorScheme.outline, CircleShape))
    }
}

/** The switch of the light or group [name], in a row with other things to tap. */
@Composable
fun LightSwitch(name: String, on: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    Switch(on, onChange, Modifier.semantics { contentDescription = name }, enabled = enabled)
}

/** Brightness (1–254) of the light or group [name]. */
@Composable
fun BrightnessSlider(name: String, value: Int?, enabled: Boolean = true, onSet: (Int) -> Unit) = LiveSlider(
    (value ?: 127).coerceIn(1, 254).toFloat(),
    { onSet(it.roundToInt()) },
    range = 1f..254f,
    enabled = enabled,
    name = stringResource(R.string.light_brightness_of, name),
)

/** A slider for whole numbers, [step] apart, with its [label] above it. */
@Composable
fun WholeSlider(value: Int, range: IntRange, step: Int = 1, label: @Composable (Int) -> String, onSet: (Int) -> Unit) {
    fun whole(v: Float) = ((v / step).roundToInt() * step).coerceIn(range)
    LiveSlider(
        value.toFloat(),
        { onSet(whole(it)) },
        range = range.first.toFloat()..range.last.toFloat(),
        name = label(value),
    ) { Text(label(whole(it)), style = MaterialTheme.typography.labelMedium) }
}

/** A light with its colour, switch and (when on) brightness; a tap opens it, except on its own page. */
@Composable
fun LightRow(vm: LightsModel, d: LightDevice, onOpen: (() -> Unit)? = null) {
    val on = d.state?.on == true
    ListItem(
        leadingContent = { ColorDot(d.state?.rgb, on) },
        headlineContent = { Text(d.name) },
        supportingContent = {
            if (on && d.brightness) {
                BrightnessSlider(d.name, d.state?.brightness) { vm.control(d.name, brightness = it) }
            } else {
                Text(d.about, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                ColorAction(vm, d.name, listOf(d))
                LightSwitch(d.name, on) { vm.control(d.name, on = it) }
            }
        },
        modifier = if (onOpen == null) Modifier else Modifier.clickable(onClick = onOpen),
    )
}

/** The button for the colour or white of [target], a light or the group of [lights], where they have any. */
@Composable
fun ColorAction(vm: LightsModel, target: String, lights: List<LightDevice>) {
    val color = lights.any { it.color }
    val whites = lights.mapNotNull { d -> d.colorTemp?.takeIf { it.size == 2 } }
    if (!color && whites.isEmpty()) return
    var open by rememberSaveable { mutableStateOf(false) }
    IconButton(onClick = { open = true }) { Icon(Icons.Filled.Palette, stringResource(R.string.light_colour_of, target)) }
    if (open) {
        val now = (lights.firstOrNull { it.state?.on == true } ?: lights.first()).state
        ColorDialog(
            title = target,
            current = now?.rgb,
            color = color,
            // What all of them can do.
            whites = whites.takeIf { it.isNotEmpty() }?.let { w -> w.maxOf { it[0] }..w.minOf { it[1] } }?.takeIf { !it.isEmpty() },
            currentWhite = now?.colorTemp,
            onDismiss = { open = false },
            onColor = { vm.control(target, on = true, hex = it) },
            onWhite = { vm.control(target, on = true, colorTemp = it) },
        )
    }
}

/**
 * A colour, by hue and saturation or one of the usual ones, or a shade of
 * white ([whites] in mired). What is set goes out when the finger is lifted.
 */
@Composable
fun ColorDialog(
    title: String,
    current: String?,
    onDismiss: () -> Unit,
    onColor: (String) -> Unit,
    color: Boolean = true,
    whites: IntRange? = null,
    currentWhite: Int? = null,
    onWhite: (Int) -> Unit = {},
    onRemove: (() -> Unit)? = null,
) {
    var white by rememberSaveable { mutableStateOf(!color || (whites != null && currentWhite != null)) }
    val start = remember { (hexColor(current) ?: Color(0xFFFF8C00)).hueAndSaturation() }
    var hue by rememberSaveable { mutableFloatStateOf(start.first) }
    var saturation by rememberSaveable { mutableFloatStateOf(start.second.coerceAtLeast(0.3f)) }
    val range = whites ?: 153..500
    var mired by rememberSaveable { mutableFloatStateOf((currentWhite ?: 370).coerceIn(range).toFloat()) }
    fun of(h: Float, s: Float) = Color.hsv(h.coerceIn(0f, 360f), s.coerceIn(0f, 1f), 1f)
    val send = { onColor(of(hue, saturation).toHex()) }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (color && whites != null) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ChoiceChip(stringResource(R.string.light_white), white) { white = true }
                        ChoiceChip(stringResource(R.string.light_colour), !white) { white = false }
                    }
                }
                if (white) {
                    Bar(10.dp, Brush.horizontalGradient(listOf(Color(0xFFFF9329), Color(0xFFFFE4C4), Color(0xFFDDE6FF))))
                    // Warm (many mired) on the left, cool on the right.
                    val ends = range.first + range.last
                    val name = stringResource(R.string.light_white)
                    Slider(
                        value = ends - mired,
                        onValueChange = { mired = ends - it },
                        valueRange = range.first.toFloat()..range.last.toFloat(),
                        onValueChangeFinished = { onWhite(mired.roundToInt()) },
                        modifier = Modifier.semantics { contentDescription = name },
                    )
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        Text(stringResource(R.string.light_warm), style = MaterialTheme.typography.labelMedium)
                        Text("${(1_000_000 / mired).roundToInt()} K", style = MaterialTheme.typography.labelMedium)
                        Text(stringResource(R.string.light_cool), style = MaterialTheme.typography.labelMedium)
                    }
                } else {
                    Bar(36.dp, SolidColor(of(hue, saturation)))
                    val hueName = stringResource(R.string.light_hue)
                    Text(hueName, style = MaterialTheme.typography.labelMedium)
                    Bar(10.dp, Brush.horizontalGradient((0..6).map { of(it * 60f, 1f) }))
                    Slider(
                        value = hue,
                        onValueChange = { hue = it },
                        valueRange = 0f..360f,
                        onValueChangeFinished = send,
                        modifier = Modifier.semantics { contentDescription = hueName },
                    )
                    val saturationName = stringResource(R.string.light_saturation)
                    Text(saturationName, style = MaterialTheme.typography.labelMedium)
                    Slider(
                        value = saturation,
                        onValueChange = { saturation = it },
                        valueRange = 0.05f..1f,
                        onValueChangeFinished = send,
                        modifier = Modifier.semantics { contentDescription = saturationName },
                    )
                    FlowRow {
                        for (s in SWATCHES) {
                            ColorButton(s, stringResource(colorName(s))) {
                                hexColor(s)?.hueAndSaturation()?.let { (h, a) ->
                                    hue = h
                                    saturation = a
                                }
                                onColor(s)
                            }
                        }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_done)) } },
        dismissButton = onRemove?.let {
            { TextButton(onClick = it) { Text(stringResource(R.string.light_palette_remove_colour)) } }
        },
    )
}

/** A bar of colour, as wide as there is room. */
@Composable
private fun Bar(height: Dp, brush: Brush) {
    Box(Modifier.fillMaxWidth().height(height).clip(RoundedCornerShape(8.dp)).background(brush))
}
