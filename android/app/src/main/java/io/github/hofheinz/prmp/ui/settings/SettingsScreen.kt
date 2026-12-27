package io.github.hofheinz.prmp.ui.settings

import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.openUrl
import android.app.Application
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.LinkOff
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.runtime.remember
import io.github.hofheinz.prmp.ui.playlists.NameDialog
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.RadioButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.compose.foundation.clickable
import io.github.hofheinz.prmp.BuildConfig
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Device
import io.github.hofheinz.prmp.api.LibraryStats
import io.github.hofheinz.prmp.api.PinnedTrustManager
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.ServerConfig
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.text.DateFormat
import java.util.Date
import io.github.hofheinz.prmp.ui.plural
import androidx.compose.ui.res.pluralStringResource

/** Library counts and the paired devices for the settings; refreshed when either changes. */
class SettingsViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    private val _stats = MutableStateFlow<LibraryStats?>(null)
    val stats: StateFlow<LibraryStats?> = _stats.asStateFlow()
    private val _devices = MutableStateFlow<List<Device>>(emptyList())
    val devices: StateFlow<List<Device>> = _devices.asStateFlow()

    init {
        refresh()
        viewModelScope.launch { repo.libraryChanged.collect { refresh() } }
        viewModelScope.launch { repo.devicesChanged.collect { refresh() } }
    }

    fun refresh() {
        val api = repo.api ?: return
        viewModelScope.launch {
            runCatching { api.stats() }.onSuccess { _stats.value = it }
            if (repo.server.value?.role == "admin") runCatching { api.devices() }.onSuccess { _devices.value = it }
        }
    }

    fun revoke(d: Device) {
        val api = repo.api ?: return
        viewModelScope.launch {
            runCatching { api.revoke(d.id) }
            refresh()
        }
    }

    fun setRole(d: Device, role: String) = repo.command { setRole(d.id, role) }

    fun rescan() = repo.command { rescan() }
}

/** The settings' tabs. */
internal enum class SettingsTab(val label: Int) {
    APP(R.string.settings_tab_app),
    MUSIC(R.string.settings_tab_music),
    TV(R.string.settings_tab_tv),
    PLAYER(R.string.settings_tab_player),
}

/** Parts of a player (its capabilities) with settings on the tab for TV and video. */
private val ON_TV = setOf("subtitle_default", "keys", "volume_on_tv", "tv_standby", "tv_on", "tv_on_idle", "info_pages", "tv")

/** The tabs for a player with [capabilities]; null: not known yet. */
internal fun settingsTabs(capabilities: Collection<String>?): List<SettingsTab> =
    SettingsTab.entries.filter { it != SettingsTab.TV || capabilities == null || capabilities.any { c -> c in ON_TV } }

/** The Settings: a tab each for this app, music and sound, TV and video, and the player itself. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(onPairAnother: () -> Unit, onEditNowPlaying: () -> Unit, onSmartShuffle: () -> Unit, onSurround: () -> Unit, onLights: () -> Unit, onRemoteKeys: () -> Unit) {
    val vm: SettingsViewModel = viewModel()
    val server by vm.repo.server.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    var chosen by rememberSaveable { mutableStateOf(SettingsTab.APP) }
    val s = server ?: return
    val tabs = settingsTabs(snap?.status?.server?.capabilities)
    val tab = if (chosen in tabs) chosen else SettingsTab.APP
    // Each tab stays where it was scrolled to.
    val scroll = SettingsTab.entries.associateWith { rememberScrollState() }

    Column(Modifier.fillMaxSize()) {
        AppBar(title = { Text(stringResource(R.string.nav_settings)) }, actions = { io.github.hofheinz.prmp.ui.help.HelpAction("settings") })
        PrimaryTabRow(selectedTabIndex = tabs.indexOf(tab)) {
            for (t in tabs) {
                Tab(selected = t == tab, onClick = { chosen = t }, text = { Text(stringResource(t.label), maxLines = 2, textAlign = TextAlign.Center) })
            }
        }
        Column(Modifier.fillMaxSize().verticalScroll(scroll.getValue(tab)), horizontalAlignment = Alignment.CenterHorizontally) {
            Column(Modifier.widthIn(max = 840.dp).padding(bottom = 16.dp)) {
                when (tab) {
                    SettingsTab.APP -> AppTab(onEditNowPlaying)
                    SettingsTab.MUSIC -> MusicTab(snap != null, onSmartShuffle, onSurround, onLights)
                    SettingsTab.TV -> TvTab(snap?.status?.server?.capabilities, onRemoteKeys)
                    SettingsTab.PLAYER -> PlayerTab(vm, s, onPairAnother)
                }
            }
        }
    }
}

/** How the app looks and works on this device. */
@Composable
private fun AppTab(onEditNowPlaying: () -> Unit) {
    val ctx = LocalContext.current
    Note(stringResource(R.string.settings_tab_app_note))
    Section(stringResource(R.string.settings_appearance), line = false)
    AppearanceSettings()

    Section(stringResource(R.string.settings_screens))
    ScreenSettings(onEditNowPlaying)

    Section(stringResource(R.string.settings_behaviour))
    BehaviourSettings()

    Section(stringResource(R.string.settings_about))
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_app_version, BuildConfig.VERSION_NAME)) },
        supportingContent = { Text(stringResource(R.string.settings_license)) },
        trailingContent = {
            TextButton(onClick = {
                openUrl(ctx, "https://github.com/hofheinz/prmp")
            }) { Text(stringResource(R.string.settings_source)) }
        },
    )
}

/** What is heard: the player's sound, and what this device does for music. [known]: the player's settings are there. */
@Composable
private fun MusicTab(known: Boolean, onSmartShuffle: () -> Unit, onSurround: () -> Unit, onLights: () -> Unit) {
    Section(stringResource(R.string.settings_sound), stringResource(R.string.settings_scope_player), line = false)
    if (known) SoundSettings(onSurround, onLights) else Note(stringResource(R.string.settings_not_yet))

    Section(stringResource(R.string.smart_title), stringResource(R.string.settings_scope_device))
    val smart = LocalContext.current.app.smartShuffle
    val smartState by smart.state.collectAsStateWithLifecycle()
    val plays by androidx.compose.runtime.produceState(0, smartState.historyVersion) { value = smart.count() }
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_smart)) },
        supportingContent = { Text(pluralStringResource(R.plurals.settings_smart_detail, plays, plays)) },
        modifier = Modifier.clickable(onClick = onSmartShuffle),
    )

    Section(stringResource(R.string.settings_lyrics), stringResource(R.string.settings_scope_device))
    LyricsSettings()
}

/** What is seen on the TV, and the TV itself, for a player with [capabilities] (null: not known yet). */
@Composable
private fun TvTab(capabilities: Collection<String>?, onRemoteKeys: () -> Unit) {
    if (capabilities == null) {
        Note(stringResource(R.string.settings_not_yet))
        return
    }
    Note(stringResource(R.string.settings_tab_tv_note))
    var first = true
    if ("subtitle_default" in capabilities) {
        Section(stringResource(R.string.settings_videos), line = false)
        VideoSettings()
        first = false
    }
    if (listOf("keys", "volume_on_tv", "tv_standby", "tv_on", "tv_on_idle").any { it in capabilities }) {
        Section(stringResource(R.string.settings_tv), line = !first)
        TvSettings(onRemoteKeys)
        first = false
    }
    if ("info_pages" in capabilities) {
        Section(stringResource(R.string.pages_title), line = !first)
        InfoPagesSetting()
    }
    TvGuideSettings()
}

/** The players this device is paired with, and the operated one's library and devices. */
@Composable
private fun PlayerTab(vm: SettingsViewModel, s: ServerConfig, onPairAnother: () -> Unit) {
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val connection by vm.repo.connection.collectAsStateWithLifecycle()
    val scanning by vm.repo.scanning.collectAsStateWithLifecycle()
    val stats by vm.stats.collectAsStateWithLifecycle()
    val devices by vm.devices.collectAsStateWithLifecycle()
    val servers by vm.repo.servers.collectAsStateWithLifecycle()
    var unpairFor by rememberSaveable { mutableStateOf<Long?>(null) }
    var renameFor by rememberSaveable { mutableStateOf<Long?>(null) }
    var menuFor by remember { mutableStateOf<Long?>(null) }
    var revoke by rememberSaveable { mutableStateOf<Long?>(null) }
    var roleFor by rememberSaveable { mutableStateOf<Long?>(null) }
    LaunchedEffect(Unit) { vm.refresh() }

    // The app operates one at a time.
    Section(stringResource(R.string.settings_players), stringResource(R.string.settings_players_note), line = false)
    servers.forEach { p ->
        val active = p.id == s.id
        val address = if (':' in p.host) "[${p.host}]:${p.port}" else "${p.host}:${p.port}"
        ListItem(
            leadingContent = { RadioButton(selected = active, onClick = { vm.repo.switchTo(p.id) }) },
            headlineContent = { Text(p.title) },
            supportingContent = {
                if (active) {
                    Text(
                        address + " · " + stringResource(
                            R.string.settings_player_info,
                            snap?.status?.server?.version ?: "?",
                            stringResource(
                                when (connection) {
                                    io.github.hofheinz.prmp.data.Connection.CONNECTED -> R.string.conn_connected
                                    io.github.hofheinz.prmp.data.Connection.CONNECTING -> R.string.conn_connecting
                                    io.github.hofheinz.prmp.data.Connection.DISCONNECTED -> R.string.conn_disconnected
                                },
                            ),
                        ),
                    )
                } else {
                    Text(address)
                }
            },
            trailingContent = {
                Box {
                    IconButton(onClick = { menuFor = p.id }) { Icon(Icons.Filled.MoreVert, stringResource(R.string.action_more)) }
                    DropdownMenu(expanded = menuFor == p.id, onDismissRequest = { menuFor = null }) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.action_rename)) },
                            leadingIcon = { Icon(Icons.Filled.Edit, null) },
                            onClick = { menuFor = null; renameFor = p.id },
                        )
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.action_unpair)) },
                            leadingIcon = { Icon(Icons.Filled.LinkOff, null) },
                            onClick = { menuFor = null; unpairFor = p.id },
                        )
                    }
                }
            },
            modifier = Modifier.clickable(enabled = !active) { vm.repo.switchTo(p.id) },
        )
    }
    OutlinedButton(onClick = onPairAnother, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
        Text(stringResource(R.string.action_pair_another))
    }
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_fingerprint)) },
        supportingContent = { Text(PinnedTrustManager.short(s.fingerprint), fontFamily = FontFamily.Monospace) },
    )
    ListItem(
        headlineContent = { Text(stringResource(R.string.settings_role)) },
        supportingContent = { Text(if (s.role == "admin") stringResource(R.string.role_admin) else stringResource(R.string.role_control)) },
    )

    val caps = snap?.status?.server?.capabilities.orEmpty()
    if ("library" in caps || "video" in caps) {
        Section(stringResource(R.string.settings_library))
        if ("library" in caps) {
            ListItem(
                headlineContent = {
                    Text(
                        stats?.let {
                            stringResource(
                                R.string.settings_library_counts,
                                plural(R.plurals.count_artists, it.artists),
                                plural(R.plurals.count_albums, it.albums),
                                plural(R.plurals.count_tracks, it.tracks),
                            )
                        } ?: "…",
                    )
                },
                supportingContent = { if (scanning) Text(stringResource(R.string.settings_scanning)) },
                trailingContent = {
                    OutlinedButton(onClick = vm::rescan, enabled = !scanning) { Text(stringResource(R.string.action_rescan)) }
                },
            )
        }
        MetadataFillItem()
        MetadataExportItem()
    }

    if (s.role == "admin" && devices.isNotEmpty()) {
        Section(stringResource(R.string.settings_devices))
        Text(
            stringResource(R.string.devices_role_hint),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 16.dp),
        )
        val fmt = DateFormat.getDateInstance(DateFormat.MEDIUM)
        for (d in devices) {
            ListItem(
                headlineContent = { Text(if (d.id == s.deviceId) stringResource(R.string.device_this, d.name) else d.name) },
                supportingContent = {
                    Text(
                        stringResource(
                            R.string.device_info,
                            if (d.role == "admin") stringResource(R.string.role_admin) else stringResource(R.string.role_control),
                            d.lastSeen?.let { fmt.format(Date(it * 1000)) } ?: "–",
                        ),
                    )
                },
                trailingContent = {
                    if (d.id != s.deviceId) {
                        IconButton(onClick = { revoke = d.id }) { Icon(Icons.Filled.Delete, stringResource(R.string.action_remove)) }
                    }
                },
                modifier = Modifier.clickable { roleFor = d.id },
            )
        }
    }

    unpairFor?.let { id ->
        val p = servers.firstOrNull { it.id == id }
        if (p == null) {
            unpairFor = null
            return@let
        }
        AlertDialog(
            onDismissRequest = { unpairFor = null },
            title = { Text(stringResource(R.string.unpair_title)) },
            text = { Text(stringResource(R.string.unpair_text, p.title)) },
            confirmButton = {
                TextButton(onClick = {
                    unpairFor = null
                    vm.repo.removeThisDevice(id)
                }) { Text(stringResource(R.string.action_unpair)) }
            },
            dismissButton = { TextButton(onClick = { unpairFor = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    renameFor?.let { id ->
        val p = servers.firstOrNull { it.id == id }
        if (p == null) {
            renameFor = null
            return@let
        }
        NameDialog(R.string.action_rename, p.title, onDismiss = { renameFor = null }) { name ->
            renameFor = null
            // The player's own name (or its address) again: no name of this device's.
            vm.repo.rename(id, if (name == p.name || name == p.host) "" else name)
        }
    }
    roleFor?.let { id ->
        val d = devices.firstOrNull { it.id == id }
        if (d == null) {
            roleFor = null
            return@let
        }
        AlertDialog(
            onDismissRequest = { roleFor = null },
            title = { Text(stringResource(R.string.device_role_title, d.name)) },
            text = {
                Column {
                    for ((role, label, text) in listOf(
                        Triple("admin", R.string.role_admin, R.string.role_admin_text),
                        Triple("control", R.string.role_control, R.string.role_control_text),
                    )) {
                        ListItem(
                            leadingContent = { RadioButton(selected = d.role == role, onClick = null) },
                            headlineContent = { Text(stringResource(label)) },
                            supportingContent = { Text(stringResource(text)) },
                            modifier = Modifier.clickable {
                                roleFor = null
                                if (role != d.role) vm.setRole(d, role)
                            },
                        )
                    }
                }
            },
            confirmButton = { TextButton(onClick = { roleFor = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
    revoke?.let { id ->
        val d = devices.firstOrNull { it.id == id }
        AlertDialog(
            onDismissRequest = { revoke = null },
            title = { Text(stringResource(R.string.revoke_title)) },
            text = { Text(stringResource(R.string.revoke_text, d?.name ?: "?")) },
            confirmButton = {
                TextButton(onClick = {
                    revoke = null
                    d?.let(vm::revoke)
                }) { Text(stringResource(R.string.action_remove)) }
            },
            dismissButton = { TextButton(onClick = { revoke = null }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

/** A line about a whole tab, or in place of settings that are not known yet. */
@Composable
private fun Note(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp),
    )
}

/** What is on the information pages; opens them. */
@Composable
private fun InfoPagesSetting() {
    val info by LocalContext.current.app.repository.info.collectAsStateWithLifecycle()
    val nav = io.github.hofheinz.prmp.ui.LocalNavigator.current
    val pages = info?.pages.orEmpty()
    val names = pages.indices.map { io.github.hofheinz.prmp.ui.pages.infoPageName(info, it) }
    ListItem(
        headlineContent = { Text(stringResource(R.string.pages_settings)) },
        supportingContent = { Text(if (names.isEmpty()) stringResource(R.string.pages_settings_text) else names.joinToString(", ")) },
        modifier = Modifier.clickable { nav.infoPages(0) },
    )
}

/**
 * A section's heading; [note] says where its settings apply (the player, or
 * this device). Below a [line], but for a tab's first section.
 */
@Composable
internal fun Section(title: String, note: String? = null, line: Boolean = true) {
    if (line) HorizontalDivider(Modifier.padding(top = 8.dp))
    Text(
        title,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = if (note == null) 4.dp else 0.dp).semantics { heading() },
    )
    if (note != null) {
        Text(
            note,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 4.dp),
        )
    }
}
