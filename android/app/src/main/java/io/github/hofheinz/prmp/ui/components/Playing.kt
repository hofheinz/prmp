package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItemColors
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R

/** The colours of a list's row; those of one whose content is [playing] now stand out, together with a [PlayingMark]. */
@Composable
fun rowColors(playing: Boolean): ListItemColors =
    if (playing) ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.secondaryContainer) else ListItemDefaults.colors()

/** In the row of what plays now, before the row's buttons. */
@Composable
fun PlayingMark() {
    Icon(Icons.Filled.GraphicEq, stringResource(R.string.row_playing), tint = MaterialTheme.colorScheme.primary)
}

/**
 * What plays, on Now playing where there is no cover: a [picture], its
 * [name], what it plays or shows now ([title]), and a [line] about it.
 */
@Composable
fun PlayingHeader(name: String, title: String?, line: String, picture: @Composable () -> Unit) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        picture()
        Spacer(Modifier.height(16.dp))
        Text(name, style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (!title.isNullOrBlank()) {
            Spacer(Modifier.height(4.dp))
            Text(
                title,
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.primary,
                textAlign = TextAlign.Center,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.height(4.dp))
        Text(
            line,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
