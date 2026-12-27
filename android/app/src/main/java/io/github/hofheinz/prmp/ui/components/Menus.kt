package io.github.hofheinz.prmp.ui.components

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Box
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Sort
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import io.github.hofheinz.prmp.R

/** Whether a menu is open; its entries close it by themselves. */
@Stable
class MenuState {
    var open by mutableStateOf(false)

    /** Opens it: for a long press on the row it belongs to. */
    fun show() {
        open = true
    }
}

@Composable
fun rememberMenu(): MenuState = remember { MenuState() }

/** Closes the menu an entry is in. */
private val LocalMenu = compositionLocalOf<MenuState?> { null }

/** The entries of [menu] ([MenuItem]s), where it is called. */
@Composable
fun Menu(menu: MenuState, content: @Composable () -> Unit) {
    DropdownMenu(expanded = menu.open, onDismissRequest = { menu.open = false }) {
        CompositionLocalProvider(LocalMenu provides menu) { content() }
    }
}

/**
 * The ⋮ button of a screen or a row and its menu. A row whose long press
 * opens the same menu passes its [menu].
 */
@Composable
fun MoreMenu(menu: MenuState = rememberMenu(), content: @Composable () -> Unit) {
    Box {
        IconButton(onClick = menu::show) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
        Menu(menu, content)
    }
}

/** The + of a top bar where there is more than one thing to add. */
@Composable
fun AddMenu(content: @Composable () -> Unit) {
    val menu = rememberMenu()
    Box {
        IconButton(onClick = menu::show) { Icon(Icons.Filled.Add, stringResource(R.string.action_add)) }
        Menu(menu, content)
    }
}

/** An entry of a [Menu]: closes it, then does [onClick]. */
@Composable
fun MenuItem(@StringRes text: Int, icon: ImageVector, enabled: Boolean = true, onClick: () -> Unit) =
    MenuItem(stringResource(text), icon, enabled, onClick)

/** As above, with a text put together; [icon] null where none of the menu's entries has one. */
@Composable
fun MenuItem(text: String, icon: ImageVector? = null, enabled: Boolean = true, onClick: () -> Unit) {
    val menu = LocalMenu.current
    DropdownMenuItem(
        text = { Text(text) },
        leadingIcon = icon?.let { { Icon(it, null) } },
        enabled = enabled,
        onClick = {
            menu?.open = false
            onClick()
        },
    )
}

/** One of several in a [Menu], of which one is [selected] (ticked). */
@Composable
fun ChoiceItem(text: String, selected: Boolean, onClick: () -> Unit) {
    val menu = LocalMenu.current
    DropdownMenuItem(
        text = { Text(text) },
        leadingIcon = { if (selected) Icon(Icons.Filled.Check, null) },
        onClick = {
            menu?.open = false
            onClick()
        },
        modifier = Modifier.semantics { this.selected = selected },
    )
}

/** The button of a top bar that sets the order of a list: one of [options], [selected] now. */
@Composable
fun <T> SortMenu(options: List<T>, selected: T, label: (T) -> Int, onPick: (T) -> Unit) {
    val menu = rememberMenu()
    Box {
        IconButton(onClick = menu::show) { Icon(Icons.AutoMirrored.Filled.Sort, stringResource(R.string.action_sort)) }
        Menu(menu) { for (o in options) ChoiceItem(stringResource(label(o)), o == selected) { onPick(o) } }
    }
}
