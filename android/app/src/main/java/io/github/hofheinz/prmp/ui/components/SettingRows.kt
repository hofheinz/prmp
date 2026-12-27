package io.github.hofheinz.prmp.ui.components

import androidx.annotation.StringRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R

/** A row of the settings that opens something, or (without [onClick]) says something. */
@Composable
fun SettingRow(
    title: String,
    text: String? = null,
    enabled: Boolean = true,
    more: (@Composable () -> Unit)? = null,
    onClick: (() -> Unit)? = null,
) {
    ListItem(
        headlineContent = { Text(title) },
        supportingContent = supporting(text, more),
        modifier = if (onClick == null) Modifier else Modifier.clickable(enabled = enabled, onClick = onClick),
    )
}

/** A setting that is on or off; the whole row switches it. */
@Composable
fun SwitchSetting(
    title: String,
    checked: Boolean,
    text: String? = null,
    enabled: Boolean = true,
    more: (@Composable () -> Unit)? = null,
    onChange: (Boolean) -> Unit,
) {
    ListItem(
        headlineContent = { Text(title) },
        supportingContent = supporting(text, more),
        trailingContent = { Switch(checked = checked, onCheckedChange = null, enabled = enabled) },
        modifier = Modifier.toggleable(value = checked, enabled = enabled, role = Role.Switch, onValueChange = onChange),
    )
}

/**
 * A setting with one of [options]: the row shows the one chosen ([text]
 * explains the setting below it), a tap opens the list of them.
 */
@Composable
fun <T> ChoiceSetting(
    title: String,
    options: List<T>,
    selected: T,
    label: @Composable (T) -> String,
    text: String? = null,
    enabled: Boolean = true,
    leading: (@Composable (T) -> Unit)? = null,
    onPick: (T) -> Unit,
) {
    var open by rememberSaveable { mutableStateOf(false) }
    ListItem(
        headlineContent = { Text(title) },
        supportingContent = {
            Column {
                Text(label(selected))
                text?.let { Text(it) }
            }
        },
        modifier = Modifier.clickable(enabled = enabled) { open = true },
    )
    if (open) ChoiceDialog(title, options, selected, label, { open = false }, leading, onPick = onPick)
}

private fun supporting(text: String?, more: (@Composable () -> Unit)?): (@Composable () -> Unit)? =
    if (text == null && more == null) {
        null
    } else {
        {
            Column {
                text?.let { Text(it) }
                more?.invoke()
            }
        }
    }

/**
 * One of [options], taken with a tap; [leading] shows more of an option
 * before its name, [detail] explains it below. [more] follows the options.
 */
@Composable
fun <T> ChoiceDialog(
    title: String,
    options: List<T>,
    selected: T?,
    label: @Composable (T) -> String,
    onDismiss: () -> Unit,
    leading: (@Composable (T) -> Unit)? = null,
    detail: @Composable (T) -> String? = { null },
    more: @Composable () -> Unit = {},
    onPick: (T) -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                for (o in options) {
                    ChoiceRow(label(o), o == selected, detail = detail(o), leading = leading?.let { { it(o) } }) {
                        onPick(o)
                        onDismiss()
                    }
                }
                more()
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** One of several, of which one holds: a radio button with its [text], and [detail] below. */
@Composable
fun ChoiceRow(
    text: String,
    selected: Boolean,
    modifier: Modifier = Modifier,
    detail: String? = null,
    leading: (@Composable () -> Unit)? = null,
    onClick: () -> Unit,
) {
    OptionRow(
        text,
        detail,
        leading,
        modifier.selectable(selected = selected, role = Role.RadioButton, onClick = onClick),
    ) { RadioButton(selected = selected, onClick = null) }
}

/** One of several, of which any may hold: a tick box with its [text], and [detail] below. */
@Composable
fun CheckRow(
    text: String,
    checked: Boolean,
    modifier: Modifier = Modifier,
    detail: String? = null,
    enabled: Boolean = true,
    leading: (@Composable () -> Unit)? = null,
    onChange: (Boolean) -> Unit,
) {
    OptionRow(
        text,
        detail,
        leading,
        modifier.toggleable(value = checked, enabled = enabled, role = Role.Checkbox, onValueChange = onChange),
    ) { Checkbox(checked = checked, onCheckedChange = null, enabled = enabled) }
}

@Composable
private fun OptionRow(text: String, detail: String?, leading: (@Composable () -> Unit)?, modifier: Modifier, mark: @Composable () -> Unit) {
    Row(
        modifier.fillMaxWidth().heightIn(min = 48.dp).padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        mark()
        leading?.let {
            Row(Modifier.padding(start = 12.dp)) { it() }
        }
        Column(Modifier.padding(start = 12.dp)) {
            Text(text)
            detail?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
    }
}

/** [ChoiceSetting] with the texts of string resources. */
@Composable
fun <T> ChoiceSetting(@StringRes title: Int, options: List<T>, selected: T, label: (T) -> Int, @StringRes text: Int? = null, onPick: (T) -> Unit) =
    ChoiceSetting(stringResource(title), options, selected, { stringResource(label(it)) }, text?.let { stringResource(it) }, onPick = onPick)

/** [SwitchSetting] with the texts of string resources. */
@Composable
fun SwitchSetting(@StringRes title: Int, checked: Boolean, @StringRes text: Int? = null, enabled: Boolean = true, onChange: (Boolean) -> Unit) =
    SwitchSetting(stringResource(title), checked, text?.let { stringResource(it) }, enabled, onChange = onChange)
