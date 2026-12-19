package io.github.hofheinz.prmp.ui.settings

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
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.RadioButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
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
import androidx.compose.ui.text.font.FontFamily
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

/** The Settings tab: the player's settings, this app's, the paired devices and the library. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(onPairAnother: () -> Unit, onEditNowPlaying: () -> Unit, onSmartShuffle: () -> Unit, onSurround: () -> Unit, onLights: () -> Unit) {
    val vm: SettingsViewModel = viewModel()
    val server by vm.repo.server.collectAsStateWithLifecycle()
    val snap by vm.repo.status.collectAsStateWithLifecycle()
    val connection by vm.repo.connection.collectAsStateWithLifecycle()
    val scanning by vm.repo.scanning.collectAsStateWithLifecycle()
    val stats by vm.stats.collectAsStateWithLifecycle()
    val devices by vm.devices.collectAsStateWithLifecycle()
    var confirmUnpair by rememberSaveable { mutableStateOf(false) }
    var revoke by rememberSaveable { mutableStateOf<Long?>(null) }
    var roleFor by rememberSaveable { mutableStateOf<Long?>(null) }
    val ctx = LocalContext.current
    val s = server ?: return
    LaunchedEffect(Unit) { vm.refresh() }

    Column(Modifier.fillMaxSize()) {
        TopAppBar(title = { Text(stringResource(R.string.nav_settings)) }, actions = { io.github.hofheinz.prmp.ui.help.HelpAction("settings") })
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
        Column(Modifier.widthIn(max = 840.dp)) {
            Section(stringResource(R.string.settings_player))
            ListItem(
                headlineContent = { Text("${s.host}:${s.port}") },
                supportingContent = {
                    Text(
                        stringResource(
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
                },
            )
            ListItem(
                headlineContent = { Text(stringResource(R.string.settings_fingerprint)) },
                supportingContent = { Text(PinnedTrustManager.short(s.fingerprint), fontFamily = FontFamily.Monospace) },
            )
            ListItem(
                headlineContent = { Text(stringResource(R.string.settings_role)) },
                supportingContent = { Text(if (s.role == "admin") stringResource(R.string.role_admin) else stringResource(R.string.role_control)) },
            )

            Section(stringResource(R.string.settings_sound), stringResource(R.string.settings_scope_player))
            SoundSettings(onSurround, onLights)

            if ("subtitle_default" in snap?.status?.server?.capabilities.orEmpty()) {
                Section(stringResource(R.string.settings_videos), stringResource(R.string.settings_scope_player))
                VideoSettings()
            }

            val smart = ctx.app.smartShuffle
            val smartState by smart.state.collectAsStateWithLifecycle()
            val plays by androidx.compose.runtime.produceState(0, smartState.historyVersion) { value = smart.count() }
            ListItem(
                headlineContent = { Text(stringResource(R.string.settings_smart)) },
                supportingContent = { Text(androidx.compose.ui.res.pluralStringResource(R.plurals.settings_smart_detail, plays, plays)) },
                modifier = Modifier.clickable(onClick = onSmartShuffle),
            )

            Section(stringResource(R.string.settings_appearance), stringResource(R.string.settings_scope_device))
            AppearanceSettings()

            Section(stringResource(R.string.settings_behaviour))
            BehaviourSettings(onEditNowPlaying)

            Section(stringResource(R.string.settings_online))
            OnlineSettings()

            Section(stringResource(R.string.settings_music_library))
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

            Section(stringResource(R.string.settings_this_device))
            Column(Modifier.padding(horizontal = 16.dp)) {
                OutlinedButton(onClick = onPairAnother) { Text(stringResource(R.string.action_pair_again)) }
                TextButton(onClick = { confirmUnpair = true }) {
                    Text(stringResource(R.string.action_unpair), color = MaterialTheme.colorScheme.error)
                }
            }

            Section(stringResource(R.string.settings_about))
            ListItem(
                headlineContent = { Text(stringResource(R.string.settings_app_version, BuildConfig.VERSION_NAME)) },
                supportingContent = { Text(stringResource(R.string.settings_license)) },
                modifier = Modifier.padding(bottom = 16.dp),
                trailingContent = {
                    TextButton(onClick = {
                        openUrl(ctx, "https://github.com/hofheinz/prmp")
                    }) { Text(stringResource(R.string.settings_source)) }
                },
            )
        }
        }
    }

    if (confirmUnpair) {
        AlertDialog(
            onDismissRequest = { confirmUnpair = false },
            title = { Text(stringResource(R.string.unpair_title)) },
            text = { Text(stringResource(R.string.unpair_text)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmUnpair = false
                    vm.repo.removeThisDevice()
                }) { Text(stringResource(R.string.action_unpair)) }
            },
            dismissButton = { TextButton(onClick = { confirmUnpair = false }) { Text(stringResource(R.string.action_cancel)) } },
        )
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

/** A section heading; [note] says where its settings apply (the player, or this device). */
@Composable
private fun Section(title: String, note: String? = null) {
    HorizontalDivider(Modifier.padding(top = 8.dp))
    Text(
        title,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = if (note == null) 4.dp else 0.dp),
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
