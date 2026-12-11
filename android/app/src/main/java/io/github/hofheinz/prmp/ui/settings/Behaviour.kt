package io.github.hofheinz.prmp.ui.settings

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.automirrored.filled.VolumeDown
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.Surface
import io.github.hofheinz.prmp.data.NowRows
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.PlaylistAdd
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.Lyrics
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Repeat
import androidx.compose.material.icons.filled.Shuffle
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.LibraryLayout
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.data.NowLayout
import io.github.hofheinz.prmp.data.QueueLongPress
import io.github.hofheinz.prmp.data.SwipeAction
import io.github.hofheinz.prmp.data.TapAction
import io.github.hofheinz.prmp.data.UiScale
import io.github.hofheinz.prmp.data.VolumeKeys
import io.github.hofheinz.prmp.ui.components.label
import io.github.hofheinz.prmp.ui.components.rememberReorderState
import io.github.hofheinz.prmp.ui.components.dragHandle
import io.github.hofheinz.prmp.ui.components.reorderableItem

fun TapAction.label(): Int = when (this) {
    TapAction.PLAY_FROM_HERE -> R.string.tap_play_from_here
    TapAction.PLAY_NOW -> R.string.tap_play_now
    TapAction.PLAY_NEXT -> R.string.action_play_next
    TapAction.ADD_TO_QUEUE -> R.string.action_add_to_queue
    TapAction.SHOW_MENU -> R.string.tap_menu
    TapAction.SHOW_INFO -> R.string.action_info
    TapAction.ADD_TO_PLAYLIST -> R.string.action_add_to_playlist
    TapAction.FAVORITE -> R.string.action_toggle_favorite
}

fun QueueLongPress.label(): Int = when (this) {
    QueueLongPress.REORDER -> R.string.long_press_reorder
    QueueLongPress.SHOW_MENU -> R.string.tap_menu
    QueueLongPress.PLAY_NOW -> R.string.action_play_this
    QueueLongPress.PLAY_NEXT -> R.string.action_play_next
    QueueLongPress.MOVE_TO_END -> R.string.action_move_to_end
    QueueLongPress.REMOVE -> R.string.action_remove
    QueueLongPress.FAVORITE -> R.string.action_toggle_favorite
    QueueLongPress.SHOW_INFO -> R.string.action_info
}

fun VolumeKeys.label(): Int = when (this) {
    VolumeKeys.OUTPUT -> R.string.volume_keys_output
    VolumeKeys.PLAYER -> R.string.volume_keys_player
    VolumeKeys.DEVICE -> R.string.volume_keys_device
}

fun LibraryLayout.label(): Int = when (this) {
    LibraryLayout.TILES -> R.string.layout_tiles
    LibraryLayout.LIST -> R.string.layout_list
}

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
}

/** "Behaviour" settings: taps, swipes, the "Now playing" layout. */
@Composable
fun BehaviourSettings(onEditNowPlaying: () -> Unit) {
    val settings = LocalContext.current.app.settings
    val p by settings.state.collectAsStateWithLifecycle()
    var dialog by remember { mutableStateOf<String?>(null) }

    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_tap)) },
        supportingContent = { Text(stringResource(p.tap.label())) },
        modifier = Modifier.clickable { dialog = "tap" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_long_press)) },
        supportingContent = { Text(stringResource(p.longPress.label())) },
        modifier = Modifier.clickable { dialog = "long" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_queue_long_press)) },
        supportingContent = { Text(stringResource(p.queueLongPress.label())) },
        modifier = Modifier.clickable { dialog = "queueLong" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_swipe_right)) },
        supportingContent = { Text(stringResource(p.swipeStartToEnd.label())) },
        modifier = Modifier.clickable { dialog = "right" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_swipe_left)) },
        supportingContent = { Text(stringResource(p.swipeEndToStart.label())) },
        modifier = Modifier.clickable { dialog = "left" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_now_layout)) },
        supportingContent = { Text(stringResource(R.string.settings_now_layout_text)) },
        modifier = Modifier.clickable(onClick = onEditNowPlaying),
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_ui_scale)) },
        supportingContent = { Text(uiScaleLabel(p.uiScale)) },
        modifier = Modifier.clickable { dialog = "scale" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_album_layout)) },
        supportingContent = { Text(stringResource(p.albumLayout.label())) },
        modifier = Modifier.clickable { dialog = "albumLayout" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_video_layout)) },
        supportingContent = { Text(stringResource(p.videoLayout.label())) },
        modifier = Modifier.clickable { dialog = "videoLayout" },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_volume_keys)) },
        supportingContent = { Text(stringResource(p.volumeKeys.label())) },
        modifier = Modifier.clickable { dialog = "volumeKeys" },
    )
    if (p.volumeKeys != VolumeKeys.DEVICE) {
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_volume_keys_outside)) },
            supportingContent = { Text(stringResource(R.string.settings_volume_keys_outside_text)) },
            trailingContent = {
                Switch(checked = p.volumeKeysOutside, onCheckedChange = { v -> settings.update { it.copy(volumeKeysOutside = v) } })
            },
            modifier = Modifier.clickable { settings.update { it.copy(volumeKeysOutside = !it.volumeKeysOutside) } },
        )
    }
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_side_queue)) },
        supportingContent = { Text(stringResource(R.string.settings_side_queue_text)) },
        trailingContent = { Switch(checked = p.sideQueue, onCheckedChange = { v -> settings.update { it.copy(sideQueue = v) } }) },
        modifier = Modifier.clickable { settings.update { it.copy(sideQueue = !it.sideQueue) } },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_online_lyrics)) },
        supportingContent = { Text(stringResource(R.string.settings_online_lyrics_text)) },
        trailingContent = { Switch(checked = p.onlineLyrics, onCheckedChange = { v -> settings.update { it.copy(onlineLyrics = v) } }) },
        modifier = Modifier.clickable { settings.update { it.copy(onlineLyrics = !it.onlineLyrics) } },
    )
    val app = LocalContext.current.app
    val scope = rememberCoroutineScope()
    val cleared = stringResource(R.string.msg_lyrics_cleared)
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_clear_lyrics)) },
        supportingContent = { Text(stringResource(R.string.settings_clear_lyrics_text)) },
        modifier = Modifier.clickable {
            scope.launch {
                app.lyrics.clear()
                app.repository.message(cleared)
            }
        },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_online_metadata)) },
        supportingContent = { Text(stringResource(R.string.settings_online_metadata_text)) },
        trailingContent = { Switch(checked = p.onlineMetadata, onCheckedChange = { v -> settings.update { it.copy(onlineMetadata = v) } }) },
        modifier = Modifier.clickable { settings.update { it.copy(onlineMetadata = !it.onlineMetadata) } },
    )
    TvGuideSettings()
    MetadataFillItem()
    MetadataExportItem()

    when (dialog) {
        "tap" -> Choice(R.string.settings_tap, TapAction.entries, p.tap, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(tap = v) }
        }
        "long" -> Choice(R.string.settings_long_press, TapAction.entries, p.longPress, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(longPress = v) }
        }
        "queueLong" -> Choice(R.string.settings_queue_long_press, QueueLongPress.entries, p.queueLongPress, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(queueLongPress = v) }
        }
        "right" -> Choice(R.string.settings_swipe_right, SwipeAction.entries, p.swipeStartToEnd, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(swipeStartToEnd = v) }
        }
        "scale" -> Choice(R.string.settings_ui_scale, UiScale.entries, p.uiScale, { uiScaleLabel(it) }, { dialog = null }) { v ->
            settings.update { it.copy(uiScale = v) }
        }
        "albumLayout" -> Choice(R.string.settings_album_layout, LibraryLayout.entries, p.albumLayout, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(albumLayout = v) }
        }
        "videoLayout" -> Choice(R.string.settings_video_layout, LibraryLayout.entries, p.videoLayout, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(videoLayout = v) }
        }
        "volumeKeys" -> Choice(R.string.settings_volume_keys, VolumeKeys.entries, p.volumeKeys, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(volumeKeys = v) }
        }
        "left" -> Choice(R.string.settings_swipe_left, SwipeAction.entries, p.swipeEndToStart, { stringResource(it.label()) }, { dialog = null }) { v ->
            settings.update { it.copy(swipeEndToStart = v) }
        }
    }
}

@Composable
private fun uiScaleLabel(s: UiScale): String {
    val auto = UiScale.auto(androidx.compose.ui.platform.LocalConfiguration.current.smallestScreenWidthDp)
    val pct = { f: Float -> "${(f * 100).toInt()} %" }
    return when (s) {
        UiScale.AUTO -> stringResource(R.string.ui_scale_auto, pct(auto))
        else -> pct(s.factor!!)
    }
}

@Composable
internal fun <T> Choice(title: Int, options: List<T>, selected: T, label: @Composable (T) -> String, onDismiss: () -> Unit, onPick: (T) -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(title)) },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                for (o in options) {
                    Row(
                        Modifier.fillMaxWidth()
                            .selectable(selected = o == selected, role = Role.RadioButton) { onPick(o); onDismiss() }
                            .padding(vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = o == selected, onClick = null)
                        Text(label(o), Modifier.padding(start = 12.dp))
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_close)) } },
    )
}

/** Choose and order the buttons of the "Now playing" screen. */
@OptIn(ExperimentalMaterial3Api::class)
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
    LaunchedEffect(rows) { if (!dragging) entries = NowRows.entries(rows) }
    val shown = NowRows.rows(entries)
    val hidden = NowButton.entries.filter { NowRows.rowOf(shown, it) < 0 }
    fun save(new: List<List<NowButton>>) = settings.update { it.copy(now = it.now.copy(rows = new)) }

    val list = rememberLazyListState()
    val reorder = rememberReorderState(
        list,
        onSwap = { a, b ->
            // Row breaks keep their order (a row cannot pass another).
            if (!(NowRows.isBreak(a.toString()) && NowRows.isBreak(b.toString()))) {
                dragging = true
                val from = entries.indexOf(a)
                val to = entries.indexOf(b)
                if (from >= 0 && to >= 0) entries = entries.toMutableList().apply { add(to, removeAt(from)) }
            }
        },
        onDrop = {
            dragging = false
            val new = NowRows.rows(entries)
            if (new != rows) save(new)
        },
    )

    Column(Modifier.fillMaxSize()) {
        TopAppBar(
            title = { Text(stringResource(R.string.settings_now_layout)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("now-playing")
                TextButton(onClick = { settings.update { it.copy(now = NowLayout.DEFAULT) } }) { Text(stringResource(R.string.action_reset)) }
            },
        )
        LazyColumn(Modifier.fillMaxSize(), state = list) {
            item(contentType = "header") {
                ListItem(
                    headlineContent = { Text(stringResource(R.string.now_details)) },
                    supportingContent = { Text(stringResource(R.string.now_details_text)) },
                    trailingContent = {
                        Switch(checked = p.now.details, onCheckedChange = { on -> settings.update { it.copy(now = it.now.copy(details = on)) } })
                    },
                )
                Text(
                    stringResource(R.string.now_buttons_hint),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(16.dp),
                )
                // The saved rows, not the ones being dragged: a preview that
                // changed its height in the middle of a drag moved the whole
                // list under the finger.
                NowPreview(rows)
            }
            item(contentType = "section") { Section(R.string.now_buttons_shown) }
            item(contentType = "first-row") { RowHeader(0, empty = shown.first().isEmpty(), onRemove = null) }
            items(entries, key = { it }, contentType = { "shown" }) { e ->
                if (NowRows.isBreak(e)) {
                    val row = entries.subList(0, entries.indexOf(e) + 1).count(NowRows::isBreak)
                    RowHeader(
                        row,
                        empty = shown.getOrNull(row)?.isEmpty() == true,
                        onRemove = { save(NowRows.removeRow(shown, row)) },
                        modifier = reorderableItem(reorder, e),
                        handle = Modifier.dragHandle(reorder, e),
                    )
                } else {
                    val b = NowButton.valueOf(e)
                    var menu by remember { mutableStateOf(false) }
                    val row = NowRows.rowOf(shown, b)
                    Box(reorderableItem(reorder, e)) {
                        ListItem(
                            leadingContent = { Icon(b.icon(), null) },
                            headlineContent = { Text(stringResource(b.label())) },
                            trailingContent = {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Checkbox(
                                        checked = true,
                                        onCheckedChange = { save(NowRows.hide(shown, b)) },
                                        enabled = b != NowButton.PLAY_PAUSE,
                                    )
                                    Icon(
                                        Icons.Filled.DragHandle,
                                        stringResource(R.string.action_drag),
                                        Modifier.dragHandle(reorder, e).padding(horizontal = 8.dp, vertical = 12.dp),
                                    )
                                }
                            },
                            modifier = Modifier.clickable { menu = true }.padding(start = 16.dp),
                        )
                        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                            for (r in shown.indices) {
                                if (r == row) continue
                                DropdownMenuItem(
                                    text = { Text(stringResource(R.string.now_move_to_row, r + 1)) },
                                    onClick = {
                                        menu = false
                                        save(NowRows.moveTo(shown, b, r))
                                    },
                                )
                            }
                            DropdownMenuItem(
                                text = { Text(stringResource(R.string.now_move_new_row)) },
                                onClick = {
                                    menu = false
                                    save(NowRows.moveTo(shown, b, shown.size))
                                },
                            )
                        }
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
                item(contentType = "section") { Section(R.string.now_buttons_hidden) }
                items(hidden, key = { it.name }, contentType = { "hidden" }) { b ->
                    ListItem(
                        leadingContent = { Icon(b.icon(), null) },
                        headlineContent = { Text(stringResource(b.label())) },
                        trailingContent = {
                            Checkbox(checked = false, onCheckedChange = { save(NowRows.show(shown, b)) })
                        },
                        modifier = Modifier.clickable { save(NowRows.show(shown, b)) }.animateItem(),
                    )
                }
            }
        }
    }
}

/** The head of row [row] (counted from 0) in the layout editor; [onRemove] null for the first. */
@Composable
private fun RowHeader(
    row: Int,
    empty: Boolean,
    onRemove: (() -> Unit)?,
    modifier: Modifier = Modifier,
    handle: Modifier? = null,
) {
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
        trailingContent = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (onRemove != null) {
                    IconButton(onClick = onRemove) { Icon(Icons.Filled.Close, stringResource(R.string.now_row_remove)) }
                }
                if (handle != null) {
                    Icon(
                        Icons.Filled.DragHandle,
                        stringResource(R.string.action_drag),
                        handle.padding(horizontal = 8.dp, vertical = 12.dp),
                    )
                }
            }
        },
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

@Composable
private fun Section(title: Int) {
    Text(
        stringResource(title),
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 4.dp),
    )
}

/**
 * Settings → Online: have the player write a metadata file (.prmp.toml) per
 * video into its metadata folder, to be copied next to the videos.
 */
@Composable
private fun MetadataExportItem() {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    if ("metadata_files" !in snap?.status?.server?.capabilities.orEmpty()) return
    val scope = rememberCoroutineScope()
    var running by remember { mutableStateOf(false) }
    var result by remember { mutableStateOf<String?>(null) }
    val done = stringResource(R.string.video_export_done)
    val failed = stringResource(R.string.video_export_failed)
    ListItem(
        headlineContent = { Text(stringResource(if (running) R.string.video_export_running else R.string.video_export_metadata)) },
        supportingContent = { Text(result ?: stringResource(R.string.video_export_metadata_text)) },
        modifier = Modifier.clickable(enabled = !running) {
            running = true
            scope.launch {
                try {
                    val r = repo.api?.exportVideoMetadata() ?: return@launch
                    result = done.format(r.written, r.unchanged, r.folder) +
                        (r.failed.firstOrNull()?.let { "\n" + failed.format(r.failed.size, "${it.video}: ${it.error}") } ?: "")
                    repo.message(done.format(r.written, r.unchanged, r.folder))
                } catch (e: io.github.hofheinz.prmp.api.ApiException) {
                    repo.report(e)
                } catch (e: java.io.IOException) {
                    repo.report(e.message ?: e.toString())
                } finally {
                    running = false
                }
            }
        },
    )
}

/** Settings → Online: fetch everything still missing, once, onto the player. */
@Composable
private fun MetadataFillItem() {
    val app = LocalContext.current.app
    val fill by app.metadataFill.state.collectAsStateWithLifecycle()
    ListItem(
        headlineContent = { Text(stringResource(if (fill.running) R.string.settings_fill_running else R.string.settings_fill)) },
        supportingContent = {
            Column {
                Text(
                    when {
                        fill.running -> stringResource(R.string.settings_fill_progress, fill.done, fill.total)
                        fill.error != null -> stringResource(R.string.settings_fill_failed, fill.error.orEmpty())
                        fill.finished -> stringResource(R.string.settings_fill_done, fill.videos, fill.lyrics, fill.failed) +
                            if (fill.artists > 0) "\n" + pluralStringResource(R.plurals.settings_fill_artists, fill.artists, fill.artists) else ""
                        else -> stringResource(R.string.settings_fill_text) + " " + stringResource(R.string.settings_fill_artists_text)
                    } + if (fill.downloadsOff) "\n" + stringResource(R.string.video_downloads_off) else "",
                    color = if (fill.error != null) MaterialTheme.colorScheme.error else androidx.compose.ui.graphics.Color.Unspecified,
                )
                if (fill.running && fill.total > 0) {
                    androidx.compose.material3.LinearProgressIndicator(
                        progress = { fill.done.toFloat() / fill.total },
                        modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                    )
                }
            }
        },
        trailingContent = if (fill.running) ({ TextButton(onClick = { app.metadataFill.cancel() }) { Text(stringResource(R.string.action_cancel)) } }) else null,
        modifier = Modifier.clickable(enabled = !fill.running) { app.metadataFill.start() },
    )
}
