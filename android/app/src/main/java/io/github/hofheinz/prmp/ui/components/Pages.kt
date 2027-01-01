package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.PrimaryScrollableTabRow
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** The widest a screen's text and rows get; wider windows show them in the middle. */
val CONTENT_WIDTH = 840.dp

/** The content of a screen below its top bar, no wider than [CONTENT_WIDTH]. */
@Composable
fun ContentColumn(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Box(modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.widthIn(max = CONTENT_WIDTH).fillMaxSize(), content = content)
    }
}

/**
 * A screen's [tabs] and the [page] of the one [selected]; each page comes
 * back as it was left (scrolled down, a search open). [scroll]: as wide as
 * their names, for more of them than fit beside each other.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun <T : Enum<T>> TabPages(
    tabs: List<T>,
    selected: T,
    label: (T) -> Int,
    onSelect: (T) -> Unit,
    scroll: Boolean = false,
    page: @Composable (T) -> Unit,
) {
    val row = @Composable {
        for (t in tabs) {
            val name = stringResource(label(t))
            // Two lines for several words; a single one stays whole, and runs into the space beside it if need be.
            val lines = if (scroll || ' ' !in name) 1 else 2
            Tab(
                selected = t == selected,
                onClick = { onSelect(t) },
                text = { Text(name, maxLines = lines, softWrap = lines > 1, overflow = TextOverflow.Visible, textAlign = TextAlign.Center) },
            )
        }
    }
    val index = tabs.indexOf(selected).coerceAtLeast(0)
    if (scroll) PrimaryScrollableTabRow(selectedTabIndex = index, edgePadding = 8.dp, tabs = row) else PrimaryTabRow(selectedTabIndex = index, tabs = row)
    val pages = rememberSaveableStateHolder()
    pages.SaveableStateProvider(selected.name) { page(selected) }
}
