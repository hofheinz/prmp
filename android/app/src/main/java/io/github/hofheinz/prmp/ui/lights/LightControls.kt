package io.github.hofheinz.prmp.ui.lights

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
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import kotlin.math.roundToInt

/** `#rrggbb` as a colour. */
fun hexColor(hex: String?): Color? = hex?.removePrefix("#")?.toLongOrNull(16)?.let { Color(0xFF000000 or it) }

fun Color.toHex(): String = "#%02x%02x%02x".format((red * 255).roundToInt(), (green * 255).roundToInt(), (blue * 255).roundToInt())

/** A dot in the light's current colour (grey when off). */
@Composable
fun ColorDot(hex: String?, on: Boolean, modifier: Modifier = Modifier) {
    val c = if (on) hexColor(hex) ?: Color(0xFFFFC27A) else MaterialTheme.colorScheme.surfaceVariant
    Box(modifier.size(28.dp).clip(CircleShape).background(c).border(1.dp, MaterialTheme.colorScheme.outline, CircleShape))
}

/** Brightness 1–254 (as Zigbee2MQTT has it), sent when released. */
@Composable
fun BrightnessSlider(value: Int?, modifier: Modifier = Modifier, enabled: Boolean = true, onSet: (Int) -> Unit) {
    var v by remember(value) { mutableFloatStateOf((value ?: 127).coerceIn(1, 254).toFloat()) }
    Slider(
        value = v,
        onValueChange = { v = it },
        onValueChangeFinished = { onSet(v.roundToInt()) },
        valueRange = 1f..254f,
        enabled = enabled,
        modifier = modifier,
    )
}

private val SWATCHES = listOf("#ff2a00", "#ff8c00", "#ffd000", "#7cff00", "#00ff88", "#00d0ff", "#0040ff", "#8a00ff", "#ff00c8", "#ff4d6d")

/**
 * Colour or white for a light or group: hue and saturation sliders with
 * swatches, or a colour-temperature slider ([ctRange] in mired).
 */
@Composable
fun ColorDialog(
    title: String,
    color: Boolean,
    ctRange: IntRange?,
    current: String?,
    currentCt: Int?,
    onDismiss: () -> Unit,
    onColor: (String) -> Unit,
    onTemp: (Int) -> Unit,
) {
    var mode by rememberSaveable { mutableStateOf(if (color && (ctRange == null || currentCt == null)) "color" else "white") }
    val start = hexColor(current) ?: Color(0xFFFF8C00)
    val hsv = FloatArray(3).also { android.graphics.Color.colorToHSV(android.graphics.Color.rgb((start.red * 255).toInt(), (start.green * 255).toInt(), (start.blue * 255).toInt()), it) }
    var hue by rememberSaveable { mutableFloatStateOf(hsv[0]) }
    var sat by rememberSaveable { mutableFloatStateOf(hsv[1].coerceAtLeast(0.3f)) }
    val range = ctRange ?: 153..500
    var ct by rememberSaveable { mutableFloatStateOf((currentCt ?: 370).coerceIn(range.first, range.last).toFloat()) }
    fun hsvColor(h: Float, s: Float) = Color.hsv(h.coerceIn(0f, 360f), s.coerceIn(0f, 1f), 1f)

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (color && ctRange != null) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        FilterChip(selected = mode == "white", onClick = { mode = "white" }, label = { Text(stringResource(R.string.light_white)) })
                        FilterChip(selected = mode == "color", onClick = { mode = "color" }, label = { Text(stringResource(R.string.light_colour)) })
                    }
                }
                if (mode == "color" && color) {
                    Box(Modifier.fillMaxWidth().height(36.dp).clip(RoundedCornerShape(8.dp)).background(hsvColor(hue, sat)))
                    Text(stringResource(R.string.light_hue), style = MaterialTheme.typography.labelMedium)
                    Box(Modifier.fillMaxWidth().height(10.dp).clip(RoundedCornerShape(5.dp)).background(Brush.horizontalGradient((0..6).map { hsvColor(it * 60f, 1f) })))
                    Slider(value = hue, onValueChange = { hue = it }, valueRange = 0f..360f, onValueChangeFinished = { onColor(hsvColor(hue, sat).toHex()) })
                    Text(stringResource(R.string.light_saturation), style = MaterialTheme.typography.labelMedium)
                    Slider(value = sat, onValueChange = { sat = it }, valueRange = 0.05f..1f, onValueChangeFinished = { onColor(hsvColor(hue, sat).toHex()) })
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        SWATCHES.forEach { h ->
                            val c = hexColor(h)!!
                            Box(
                                Modifier.size(36.dp).clip(CircleShape).background(c).clickable {
                                    val out = FloatArray(3)
                                    android.graphics.Color.colorToHSV(android.graphics.Color.parseColor(h), out)
                                    hue = out[0]
                                    sat = out[1]
                                    onColor(h)
                                },
                            )
                        }
                    }
                } else {
                    // Warm (high mired) on the left, cool on the right.
                    Box(
                        Modifier.fillMaxWidth().height(10.dp).clip(RoundedCornerShape(5.dp))
                            .background(Brush.horizontalGradient(listOf(Color(0xFFFF9329), Color(0xFFFFE4C4), Color(0xFFDDE6FF)))),
                    )
                    Slider(
                        value = (range.last + range.first) - ct,
                        onValueChange = { ct = (range.last + range.first) - it },
                        valueRange = range.first.toFloat()..range.last.toFloat(),
                        onValueChangeFinished = { onTemp(ct.roundToInt()) },
                    )
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                        Text(stringResource(R.string.light_warm), style = MaterialTheme.typography.labelMedium)
                        Text("${(1_000_000 / ct).roundToInt()} K", style = MaterialTheme.typography.labelMedium)
                        Text(stringResource(R.string.light_cool), style = MaterialTheme.typography.labelMedium)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_done)) } },
    )
}

/** Ask for a name (rooms, groups, scenes, devices). */
@Composable
fun NameDialog(title: String, initial: String = "", onDismiss: () -> Unit, extra: @Composable () -> Unit = {}, onOk: (String) -> Unit) {
    var name by rememberSaveable { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(value = name, onValueChange = { name = it.take(64) }, singleLine = true, label = { Text(stringResource(R.string.light_name)) })
                extra()
            }
        },
        confirmButton = {
            TextButton(enabled = name.isNotBlank() && name.none { it in "/+#" }, onClick = { onOk(name.trim()); onDismiss() }) {
                Text(stringResource(R.string.action_ok))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** A short explanation under a section title. */
@Composable
fun Hint(text: String, modifier: Modifier = Modifier) {
    Text(text, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = modifier.padding(vertical = 4.dp))
}

@Composable
fun SectionTitle(text: String) {
    Text(text, style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(top = 12.dp, bottom = 4.dp))
}
