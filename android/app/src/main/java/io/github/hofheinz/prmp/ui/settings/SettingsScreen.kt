package io.github.hofheinz.prmp.ui.settings

import android.app.Application
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.AdminPanelSettings
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.LinkOff
import androidx.compose.material3.ListItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.BuildConfig
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Device
import io.github.hofheinz.prmp.api.LibraryStats
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.api.PinnedTrustManager
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Connection
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.ServerConfig
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.data.parts
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceDialog
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.MenuItem
import io.github.hofheinz.prmp.ui.components.MoreMenu
import io.github.hofheinz.prmp.ui.components.NameDialog
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.TabPages
import io.github.hofheinz.prmp.ui.date
import io.github.hofheinz.prmp.ui.openUrl
import io.github.hofheinz.prmp.ui.pages.infoPageName
import io.github.hofheinz.prmp.ui.plural
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

/** Library counts and the paired devices for the settings; loaded again when either changes. */
class SettingsViewModel(application: Application) : AndroidViewModel(application) {
    val repo = application.app.repository
    val stats: Loader<LibraryStats> = Loader(repo, viewModelScope) { stats() }
    val devices: Loader<List<Device>> = Loader(repo, viewModelScope) { devices() }

    init {
        viewModelScope.launch { repo.libraryChanged.collect { if (stats.used) stats.load() } }
        viewModelScope.launch { repo.devicesChanged.collect { if (devices.used) devices.load() } }
        // Not those of the player before.
        viewModelScope.launch {
            repo.server.map { it?.id }.distinctUntilChanged().drop(1).collect {
                for (l in listOf(stats, devices)) {
                    val shown = l.used
                    l.clear()
                    if (shown) l.load()
                }
            }
        }
    }

    fun remove(d: Device) = repo.command {
        revoke(d.id)
        devices.load()
    }

    fun setRole(d: Device, role: String) = repo.command { setRole(d.id, role) }

    fun rescan() = repo.command { rescan() }
}

/** The settings' tabs. */
enum class SettingsTab(val label: Int) {
    APP(R.string.settings_tab_app),
    MUSIC(R.string.settings_tab_music),
    TV(R.string.settings_tab_tv),
    PLAYER(R.string.settings_tab_player),
}

/** The screens the settings lead to. */
class SettingsLinks(
    val pairAnother: () -> Unit,
    val nowPlayingLayout: () -> Unit,
    val smartShuffle: () -> Unit,
    val surround: () -> Unit,
    val musicLights: () -> Unit,
    val remoteKeys: () -> Unit,
    val infoPagesSetup: () -> Unit,
    val channels: () -> Unit,
    val slideshow: () -> Unit,
    val photoUpload: () -> Unit,
    val sendToComputer: () -> Unit,
)

/** The roles a device can have. */
private val ROLES = listOf("admin", "control")

private fun roleLabel(role: String): Int = if (role == "admin") R.string.role_admin else R.string.role_control

private fun roleText(role: String): Int = if (role == "admin") R.string.role_admin_text else R.string.role_control_text

private fun connectionLabel(c: Connection): Int = when (c) {
    Connection.CONNECTED -> R.string.conn_connected
    Connection.CONNECTING -> R.string.conn_connecting
    Connection.DISCONNECTED -> R.string.conn_disconnected
}

/** Whether a player with [parts] (null: not known yet) shows anything on a TV: only then the tab for it. */
internal fun settingsTabs(parts: Set<Part>?): List<SettingsTab> =
    SettingsTab.entries.filter { it != SettingsTab.TV || parts == null || listOf(Part.VIDEO_OUTPUT, Part.KEYS, Part.INFO_PAGES, Part.PHOTOS).any { p -> p in parts } }

/** The Settings: a tab each for this app, music and sound, TV and video, and the player itself. */
@Composable
fun SettingsScreen(chosen: SettingsTab, onTab: (SettingsTab) -> Unit, links: SettingsLinks) {
    val vm: SettingsViewModel = viewModel()
    val server by vm.repo.server.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val s = server ?: return
    val tabs = settingsTabs(snap.parts)

    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.nav_settings), help = "settings")
        TabPages(tabs, if (chosen in tabs) chosen else SettingsTab.APP, { it.label }, onTab) { tab ->
            ContentColumn(Modifier.verticalScroll(rememberScrollState())) {
                when (tab) {
                    SettingsTab.APP -> AppTab(snap.has(Part.PHOTO_UPLOADS), links)
                    SettingsTab.MUSIC -> MusicTab(snap != null, links)
                    SettingsTab.TV -> TvTab(snap.parts, s.role == "admin", links)
                    SettingsTab.PLAYER -> PlayerTab(vm, s, links)
                }
                Spacer(Modifier.height(16.dp))
            }
        }
    }
}

/** How the app looks and works on this device; [uploads]: the player takes photos from it. */
@Composable
private fun AppTab(uploads: Boolean, links: SettingsLinks) {
    val ctx = LocalContext.current
    Hint(stringResource(R.string.settings_tab_app_note), Modifier.padding(top = 12.dp))
    SectionTitle(stringResource(R.string.settings_appearance))
    AppearanceSettings()

    SectionTitle(stringResource(R.string.settings_screens), line = true)
    ScreenSettings(links.nowPlayingLayout)

    SectionTitle(stringResource(R.string.settings_behaviour), line = true)
    BehaviourSettings()

    SectionTitle(stringResource(R.string.nav_photos), line = true)
    if (uploads) {
        val upload by ctx.app.photoUploads.settings.collectAsStateWithLifecycle()
        SettingRow(stringResource(R.string.upload_title), stringResource(if (upload.on) R.string.upload_is_on else R.string.upload_is_off), onClick = links.photoUpload)
    }
    // Also while the player cannot be reached: it is for trips.
    SettingRow(stringResource(R.string.send_title), stringResource(R.string.send_about), onClick = links.sendToComputer)

    SectionTitle(stringResource(R.string.settings_about), line = true)
    SettingRow(stringResource(R.string.settings_app_version, BuildConfig.VERSION_NAME), stringResource(R.string.settings_license))
    SettingRow(stringResource(R.string.settings_source), SOURCE) { openUrl(ctx, "https://$SOURCE") }
}

/** Where the app and the player are developed. */
private const val SOURCE = "github.com/hofheinz/prmp"

/** What is heard: the player's sound, and what this device does for music. [known]: the player's settings are there. */
@Composable
private fun MusicTab(known: Boolean, links: SettingsLinks) {
    SectionTitle(stringResource(R.string.settings_sound))
    Hint(stringResource(R.string.settings_scope_player))
    if (known) SoundSettings(links.surround, links.musicLights) else Hint(stringResource(R.string.settings_not_yet))

    SectionTitle(stringResource(R.string.smart_title), line = true)
    Hint(stringResource(R.string.settings_scope_device))
    val smart = LocalContext.current.app.smartShuffle
    val smartState by smart.state.collectAsStateWithLifecycle()
    val plays by produceState(0, smartState.historyVersion) { value = smart.count() }
    SettingRow(stringResource(R.string.settings_smart), plural(R.plurals.settings_smart_detail, plays), onClick = links.smartShuffle)

    SectionTitle(stringResource(R.string.settings_lyrics), line = true)
    Hint(stringResource(R.string.settings_scope_device))
    LyricsSettings()
}

/**
 * What is seen on the TV, and the TV itself, for a player with [parts]
 * (null: not known yet); some of it only for an [admin] device.
 */
@Composable
private fun TvTab(parts: Set<Part>?, admin: Boolean, links: SettingsLinks) {
    if (parts == null) {
        Hint(stringResource(R.string.settings_not_yet), Modifier.padding(top = 12.dp))
        return
    }
    Hint(stringResource(R.string.settings_tab_tv_note), Modifier.padding(top = 12.dp))
    if (Part.VIDEO_OUTPUT in parts) {
        SectionTitle(stringResource(R.string.settings_videos))
        VideoSettings()
    }
    SectionTitle(stringResource(R.string.settings_tv), line = Part.VIDEO_OUTPUT in parts)
    TvSettings(links.remoteKeys)
    if (Part.INFO_PAGES in parts) {
        SectionTitle(stringResource(R.string.pages_title), line = true)
        InfoPagesSetting(links.infoPagesSetup.takeIf { admin })
    }
    if (Part.PHOTOS in parts) {
        SectionTitle(stringResource(R.string.nav_photos), line = true)
        SettingRow(stringResource(R.string.photos_settings), stringResource(R.string.photos_settings_text), onClick = links.slideshow)
    }
    if (Part.TV in parts) {
        SectionTitle(stringResource(R.string.nav_tv), line = true)
        if (admin) SettingRow(stringResource(R.string.tv_manage), stringResource(R.string.settings_channels_text), onClick = links.channels)
        TvGuideSettings(admin)
    }
}

/** The players this device is paired with, and the library and devices of [s], the one operated. */
@Composable
private fun PlayerTab(vm: SettingsViewModel, s: ServerConfig, links: SettingsLinks) {
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    SectionTitle(stringResource(R.string.settings_players))
    Hint(stringResource(R.string.settings_players_note))
    Players(vm, s)
    OutlinedButton(onClick = links.pairAnother, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
        Text(stringResource(R.string.action_pair_another))
    }
    SettingRow(
        stringResource(R.string.settings_fingerprint),
        more = { Text(PinnedTrustManager.short(s.fingerprint), fontFamily = FontFamily.Monospace) },
    )
    SettingRow(stringResource(R.string.settings_role), stringResource(roleLabel(s.role)))

    val music = snap.has(Part.MUSIC)
    if (music || snap.has(Part.VIDEOS)) {
        SectionTitle(stringResource(R.string.settings_library), line = true)
        if (music) LibraryCounts(vm)
        MetadataFillItem()
        MetadataExportItem()
    }
    if (s.role == "admin") {
        SectionTitle(stringResource(R.string.settings_devices), line = true)
        Devices(vm, s)
    }
}

/** The players this device is paired with; the app operates [s], a tap on another one switches to it. */
@Composable
private fun Players(vm: SettingsViewModel, s: ServerConfig) {
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val connection by vm.repo.connection.collectAsStateWithLifecycle()
    val servers by vm.repo.servers.collectAsStateWithLifecycle()
    var unpairing by rememberSaveable { mutableStateOf<Long?>(null) }
    var renaming by rememberSaveable { mutableStateOf<Long?>(null) }
    for (p in servers) {
        val active = p.id == s.id
        val address = if (':' in p.host) "[${p.host}]:${p.port}" else "${p.host}:${p.port}"
        ListItem(
            leadingContent = { RadioButton(selected = active, onClick = null) },
            headlineContent = { Text(p.title) },
            supportingContent = {
                val version = snap?.status?.server?.version ?: "?"
                Text(
                    if (active) address + " · " + stringResource(R.string.settings_player_info, version, stringResource(connectionLabel(connection)))
                    else address,
                )
            },
            trailingContent = {
                MoreMenu {
                    MenuItem(R.string.action_rename, Icons.Filled.Edit) { renaming = p.id }
                    MenuItem(R.string.action_unpair, Icons.Filled.LinkOff) { unpairing = p.id }
                }
            },
            modifier = Modifier.selectable(selected = active, role = Role.RadioButton) { if (!active) vm.repo.switchTo(p.id) },
        )
    }
    servers.firstOrNull { it.id == unpairing }?.let { p ->
        ConfirmDialog(
            stringResource(R.string.unpair_title),
            stringResource(R.string.unpair_text, p.title),
            stringResource(R.string.action_unpair),
            onDismiss = { unpairing = null },
        ) { vm.repo.removeThisDevice(p.id) }
    }
    servers.firstOrNull { it.id == renaming }?.let { p ->
        NameDialog(stringResource(R.string.action_rename), p.title, onDismiss = { renaming = null }) { name ->
            // The player's own name (or its address) again: no name of this device's.
            vm.repo.rename(p.id, if (name == p.name || name == p.host) "" else name)
        }
    }
}

/** How much music the player has, and the button to look through its folder again. */
@Composable
private fun LibraryCounts(vm: SettingsViewModel) {
    val scanning by vm.repo.scanning.collectAsStateWithLifecycle()
    val stats by vm.stats.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { vm.stats.load() }
    LoadBox(stats, vm.stats::retry) {
        ListItem(
            headlineContent = {
                Text(
                    stringResource(
                        R.string.settings_library_counts,
                        plural(R.plurals.count_artists, it.artists),
                        plural(R.plurals.count_albums, it.albums),
                        plural(R.plurals.count_tracks, it.tracks),
                    ),
                )
            },
            supportingContent = { if (scanning) Text(stringResource(R.string.settings_scanning)) },
            trailingContent = {
                OutlinedButton(onClick = vm::rescan, enabled = !scanning) { Text(stringResource(R.string.action_rescan)) }
            },
        )
    }
}

/** The devices paired with [s]: their roles, and removing them. */
@Composable
private fun Devices(vm: SettingsViewModel, s: ServerConfig) {
    val devices by vm.devices.state.collectAsStateWithLifecycle()
    var role by rememberSaveable { mutableStateOf<Long?>(null) }
    var removing by rememberSaveable { mutableStateOf<Long?>(null) }
    LaunchedEffect(Unit) { vm.devices.load() }
    LoadBox(devices, vm.devices::retry) { all ->
        for (d in all) {
            val seen = d.lastSeen?.let { date(it) } ?: "–"
            ListItem(
                headlineContent = { Text(if (d.id == s.deviceId) stringResource(R.string.device_this, d.name) else d.name) },
                supportingContent = { Text(stringResource(R.string.device_info, stringResource(roleLabel(d.role)), seen)) },
                trailingContent = {
                    MoreMenu {
                        MenuItem(R.string.device_role, Icons.Filled.AdminPanelSettings) { role = d.id }
                        // This one goes by unpairing it, above.
                        if (d.id != s.deviceId) MenuItem(R.string.action_remove, Icons.Filled.Delete) { removing = d.id }
                    }
                },
                modifier = Modifier.clickable { role = d.id },
            )
        }
        all.firstOrNull { it.id == role }?.let { d ->
            ChoiceDialog(
                stringResource(R.string.device_role_title, d.name),
                ROLES,
                d.role,
                { stringResource(roleLabel(it)) },
                onDismiss = { role = null },
                detail = { stringResource(roleText(it)) },
            ) { if (it != d.role) vm.setRole(d, it) }
        }
        all.firstOrNull { it.id == removing }?.let { d ->
            ConfirmDialog(
                stringResource(R.string.revoke_title, d.name),
                stringResource(R.string.revoke_text),
                stringResource(R.string.action_remove),
                onDismiss = { removing = null },
            ) { vm.remove(d) }
        }
    }
}

/** What is on the information pages: opens their [setup], or (null) the pages themselves. */
@Composable
private fun InfoPagesSetting(setup: (() -> Unit)?) {
    val info by LocalContext.current.app.repository.info.collectAsStateWithLifecycle()
    val nav = LocalNavigator.current
    val names = info?.pages?.indices?.map { infoPageName(info, it) }
    SettingRow(
        stringResource(if (setup != null) R.string.pages_edit else R.string.pages_view_here),
        if (names?.isEmpty() == true) stringResource(R.string.pages_settings_text) else names?.joinToString(", "),
        onClick = setup ?: { nav.infoPages(0) },
    )
}
