package io.github.hofheinz.prmp.ui.components

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ViewList
import androidx.compose.material.icons.filled.GridView
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.data.LibraryLayout

/**
 * Top-bar button that switches a library view between tiles and a list;
 * it shows the layout a tap switches to.
 */
@Composable
fun LayoutToggle(layout: LibraryLayout, onChange: (LibraryLayout) -> Unit) {
    when (layout) {
        LibraryLayout.TILES -> IconButton(onClick = { onChange(LibraryLayout.LIST) }) {
            Icon(Icons.AutoMirrored.Filled.ViewList, stringResource(R.string.action_show_list))
        }
        LibraryLayout.LIST -> IconButton(onClick = { onChange(LibraryLayout.TILES) }) {
            Icon(Icons.Filled.GridView, stringResource(R.string.action_show_tiles))
        }
    }
}
