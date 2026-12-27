package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** One of several to choose from with a tap; those [selected] have a tick. [leading] is shown before its text. */
@Composable
fun ChoiceChip(text: String, selected: Boolean, leading: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
    val icon: (@Composable () -> Unit)? = if (!selected && leading == null) {
        null
    } else {
        {
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                if (selected) Icon(Icons.Filled.Check, null, Modifier.size(FilterChipDefaults.IconSize))
                leading?.invoke()
            }
        }
    }
    FilterChip(selected, onClick, label = { Text(text, maxLines = 1, overflow = TextOverflow.Ellipsis) }, leadingIcon = icon)
}

/**
 * One of [options], in a line that scrolls if need be ([inset]: from the
 * screen's edge to the other, not in a dialog).
 */
@Composable
fun <T> ChoiceChips(options: List<T>, selected: T, label: @Composable (T) -> String, inset: Boolean = true, onPick: (T) -> Unit) {
    Row(
        Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = if (inset) 16.dp else 0.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        for (o in options) ChoiceChip(label(o), o == selected) { onPick(o) }
    }
}
