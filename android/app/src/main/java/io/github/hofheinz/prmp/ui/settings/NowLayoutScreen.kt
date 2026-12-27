package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.VolumeDown
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Dashboard
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.data.NowLayout
import io.github.hofheinz.prmp.data.NowRows
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.DragHandle
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.components.label
import io.github.hofheinz.prmp.ui.components.rememberReorderState
import io.github.hofheinz.prmp.ui.components.reorderableItem
import io.github.hofheinz.prmp.ui.theme.listsMove

fun NowButton.label(): Int = when (this) {
    NowButton.SHUFFLE -> R.string.action_shuffle
    NowButton.PREVIOUS -> R.string.action_previous
    NowButton.PLAY_PAUSE -> R.string.now_button_play_pause
    NowButton.NEXT -> R.string.action_next
    NowButton.REPEAT -> R.string.action_repeat
    NowButton.STOP -> R.string.action_stop
    NowButton.FAVORITE -> R.string.action_toggle_favorite
    NowButton.INFO -> R.string.action_info
    NowButton.ADD_TO_PLAYLIST -> R.string.action_add_to_playlist
    NowButton.VOLUME -> R.string.now_button_volume
    NowButton.LYRICS -> R.string.action_lyrics
    NowButton.LAST_CHANNEL -> R.string.now_button_last_channel
    NowButton.TV_OFF -> R.string.now_button_tv
    NowButton.INFO_PAGE -> R.string.pages_page
}

fun NowButton.icon(): ImageVector = when (this) {
    NowButton.SHUFFLE -> Icons.Filled.Shuffle
    NowButton.PREVIOUS -> Icons.Filled.SkipPrevious
    NowButton.PLAY_PAUSE -> Icons.Filled.PlayArrow
    NowButton.NEXT -> Icons.Filled.SkipNext
    NowButton.REPEAT -> Icons.Filled.Repeat
    NowButton.STOP -> Icons.Filled.Stop
    NowButton.FAVORITE -> Icons.Filled.Favorite
    NowButton.INFO -> Icons.Filled.Info
    NowButton.ADD_TO_PLAYLIST -> Icons.AutoMirrored.Filled.PlaylistAdd
    NowButton.VOLUME -> Icons.AutoMirrored.Filled.VolumeUp
    NowButton.LYRICS -> Icons.Filled.Lyrics
    NowButton.LAST_CHANNEL -> Icons.Filled.SwapHoriz
    NowButton.TV_OFF -> Icons.Filled.PowerSettingsNew
    NowButton.INFO_PAGE -> Icons.Filled.Dashboard
}

/** Choose and order the buttons of the "Now playing" screen. */
@Composable
fun NowLayoutScreen(onBack: () -> Unit) {
    val settings = LocalContext.current.app.settings
    val p by settings.state.collectAsStateWithLifecycle()
    val rows = p.now.rows
    // The shown buttons row by row, as one list with row breaks (a local
    // copy while dragging, so a button can be dragged into another row);
    // the others below, in their own section, added by ticking them.
    var entries by remember { mutableStateOf(NowRows.entries(rows)) }
    var dragging by remember { mutableStateOf(false) }
    var resetting by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(rows) { if (!dragging) entries = NowRows.entries(rows) }
    val shown = NowRows.rows(entries)
    val hidden = NowButton.entries.filter { NowRows.rowOf(shown, it) < 0 }
    fun save(new: List<List<NowButton>>) = settings.update { it.copy(now = it.now.copy(rows = new)) }

    // Puts [entry] in the place of [other]; row breaks keep their order (a row cannot pass another).
    fun swapped(entry: String, other: String): List<String>? {
        val from = entries.indexOf(entry)
        val to = entries.indexOf(other)
        if (from < 0 || to < 0 || (NowRows.isBreak(entry) && NowRows.isBreak(other))) return null
        return entries.toMutableList().apply { add(to, removeAt(from)) }
    }

    val list = rememberLazyListState()
    val reorder = rememberReorderState(
        list,
        onSwap = { a, b ->
            swapped(a.toString(), b.toString())?.let {
                dragging = true
                entries = it
            }
        },
        onDrop = {
            dragging = false
            val new = NowRows.rows(entries)
            if (new != rows) save(new)
        },
    )
    // For those who do not drag: up or down by one.
    val up = stringResource(R.string.action_move_up)
    val down = stringResource(R.string.action_move_down)
    fun moves(e: String): Modifier {
        val at = entries.indexOf(e)
        fun action(name: String, other: String?) = other?.let { swapped(e, it) }?.let { new ->
            CustomAccessibilityAction(name) { save(NowRows.rows(new)); true }
        }
        return Modifier.semantics { customActions = listOfNotNull(action(up, entries.getOrNull(at - 1)), action(down, entries.getOrNull(at + 1))) }
    }

    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.settings_now_layout), onBack, help = "now-playing") {
            TextButton(onClick = { resetting = true }, enabled = p.now != NowLayout.DEFAULT) { Text(stringResource(R.string.action_reset)) }
        }
        ContentColumn {
            LazyColumn(Modifier.fillMaxSize(), state = list) {
                item(contentType = "header") {
                    SwitchSetting(R.string.now_details, p.now.details, R.string.now_details_text) { on ->
                        settings.update { it.copy(now = it.now.copy(details = on)) }
                    }
                    Hint(stringResource(R.string.now_buttons_hint), Modifier.padding(vertical = 12.dp))
                    // The saved rows, not the ones being dragged: a preview that
                    // changed its height in the middle of a drag moved the whole
                    // list under the finger.
                    NowPreview(rows)
                }
                item(contentType = "section") { SectionTitle(stringResource(R.string.now_buttons_shown)) }
                item(contentType = "first-row") { RowHeader(0, empty = shown.first().isEmpty()) }
                items(entries, key = { it }, contentType = { "shown" }) { e ->
                    val handle = @Composable { DragHandle(reorder, e, moves(e)) }
                    if (NowRows.isBreak(e)) {
                        val row = entries.subList(0, entries.indexOf(e) + 1).count(NowRows::isBreak)
                        RowHeader(row, empty = shown.getOrNull(row)?.isEmpty() == true, modifier = reorderableItem(reorder, e, longPress = false)) {
                            IconButton(onClick = { save(NowRows.removeRow(shown, row)) }) {
                                Icon(Icons.Filled.Close, stringResource(R.string.now_row_remove))
                            }
                            handle()
                        }
                    } else {
                        val b = NowButton.valueOf(e)
                        ButtonRow(b, true, reorderableItem(reorder, e, longPress = false).padding(start = 16.dp), { save(NowRows.hide(shown, b)) }) {
                            MoreMenu {
                                for (r in shown.indices) {
                                    if (r != NowRows.rowOf(shown, b)) MenuItem(stringResource(R.string.now_move_to_row, r + 1)) { save(NowRows.moveTo(shown, b, r)) }
                                }
                                MenuItem(stringResource(R.string.now_move_new_row)) { save(NowRows.moveTo(shown, b, shown.size)) }
                            }
                            handle()
                        }
                    }
                }
                item(contentType = "add-row") {
                    TextButton(
                        onClick = { save(shown + listOf(emptyList())) },
                        modifier = Modifier.padding(start = 8.dp),
                    ) {
                        Icon(Icons.Filled.Add, null, Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(stringResource(R.string.now_row_add))
                    }
                }
                if (hidden.isNotEmpty()) {
                    item(contentType = "section") { SectionTitle(stringResource(R.string.now_buttons_hidden)) }
                    items(hidden, key = { it.name }, contentType = { "hidden" }) { b ->
                        ButtonRow(b, false, if (listsMove()) Modifier.animateItem() else Modifier, { save(NowRows.show(shown, b)) })
                    }
                }
            }
        }
    }
    if (resetting) {
        ConfirmDialog(
            stringResource(R.string.now_reset_title),
            stringResource(R.string.now_reset_text),
            stringResource(R.string.action_reset),
            onDismiss = { resetting = false },
        ) { settings.update { it.copy(now = NowLayout.DEFAULT) } }
    }
}

/** The button [b], ticked while it is [shown]; [end] follows the tick box. */
@Composable
private fun ButtonRow(b: NowButton, shown: Boolean, modifier: Modifier, onTick: () -> Unit, end: @Composable () -> Unit = {}) {
    // Play/pause is always there.
    val may = b != NowButton.PLAY_PAUSE
    ListItem(
        leadingContent = { Icon(b.icon(), null) },
        headlineContent = { Text(stringResource(b.label())) },
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Checkbox(checked = shown, onCheckedChange = null, enabled = may, modifier = Modifier.padding(horizontal = 8.dp))
                end()
            }
        },
        modifier = modifier.toggleable(value = shown, enabled = may, role = Role.Checkbox) { onTick() },
    )
}

/** The head of row [row] (counted from 0) in the layout editor; [end]: what can be done with it. */
@Composable
private fun RowHeader(row: Int, empty: Boolean, modifier: Modifier = Modifier, end: @Composable () -> Unit = {}) {
    // One line, empty or not, as tall as a button's line: heights that change
    // while dragging make the list jump.
    ListItem(
        headlineContent = {
            Text(
                stringResource(if (empty) R.string.now_row_empty else R.string.now_row, row + 1),
                style = MaterialTheme.typography.titleSmall,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        },
        trailingContent = { Row(verticalAlignment = Alignment.CenterVertically) { end() } },
        colors = ListItemDefaults.colors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
        modifier = modifier,
    )
}

/** The shown buttons as they are arranged on the screen, small. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun NowPreview(rows: List<List<NowButton>>) {
    Surface(
        shape = RoundedCornerShape(12.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp),
    ) {
        Column(
            Modifier.padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                stringResource(R.string.now_preview),
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            for (r in rows.filter { it.isNotEmpty() }) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally), modifier = Modifier.fillMaxWidth()) {
                    for (b in r) {
                        if (b == NowButton.VOLUME) {
                            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                Icon(Icons.AutoMirrored.Filled.VolumeDown, null, Modifier.size(22.dp))
                                Icon(Icons.AutoMirrored.Filled.VolumeOff, null, Modifier.size(22.dp))
                                Icon(Icons.AutoMirrored.Filled.VolumeUp, null, Modifier.size(22.dp))
                            }
                        } else {
                            Icon(
                                b.icon(),
                                stringResource(b.label()),
                                Modifier.size(if (b == NowButton.PLAY_PAUSE) 28.dp else 22.dp),
                                tint = if (b == NowButton.PLAY_PAUSE) MaterialTheme.colorScheme.primary else LocalContentColor.current,
                            )
                        }
                    }
                }
            }
        }
    }
}
