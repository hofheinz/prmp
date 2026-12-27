package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp

/**
 * The heading of a part of a screen, over rows with their own inset;
 * [inset] is false in a column that is inset already. A [line] sets it off
 * from what is above.
 */
@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier, inset: Boolean = true, line: Boolean = false) {
    if (line) HorizontalDivider(Modifier.padding(top = 8.dp))
    val side = if (inset) 16.dp else 0.dp
    Text(
        text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = modifier.padding(start = side, end = side, top = 16.dp, bottom = 4.dp).semantics { heading() },
    )
}

/** A short explanation, inset as [SectionTitle]. */
@Composable
fun Hint(text: String, modifier: Modifier = Modifier, inset: Boolean = true) {
    val side = if (inset) 16.dp else 0.dp
    Text(
        text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = modifier.padding(horizontal = side, vertical = 4.dp),
    )
}

/** A name in a text that opens something of its own (an artist, an album); plain while [onClick] is null. */
@Composable
fun LinkText(text: String, style: TextStyle, color: Color = MaterialTheme.colorScheme.primary, onClick: (() -> Unit)?) = Text(
    text,
    style = style,
    color = if (onClick == null) Color.Unspecified else color,
    modifier = if (onClick == null) Modifier else Modifier.clickable(role = Role.Button, onClick = onClick).heightIn(min = 48.dp).wrapContentHeight(),
)
