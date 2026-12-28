package io.github.hofheinz.prmp.ui.photos

import android.content.Context
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.app.ActivityCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.PhoneFolder
import io.github.hofheinz.prmp.data.PhotoAccess
import io.github.hofheinz.prmp.data.UploadProblem
import io.github.hofheinz.prmp.data.UploadSettings
import io.github.hofheinz.prmp.data.UploadState
import io.github.hofheinz.prmp.data.folderName
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.MultiChoiceDialog
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.date
import io.github.hofheinz.prmp.ui.dateTime
import io.github.hofheinz.prmp.ui.dayStart
import io.github.hofheinz.prmp.ui.openAppSettings
import io.github.hofheinz.prmp.ui.plural

/** Sending new photos of this device to the player: whether, which ones, and how it goes. */
@Composable
fun PhotoUploadScreen(onBack: () -> Unit) {
    val ctx = LocalContext.current
    val activity = LocalActivity.current
    val uploads = ctx.app.photoUploads
    val s by uploads.settings.collectAsStateWithLifecycle()
    val state by uploads.state.collectAsStateWithLifecycle()
    var access by remember { mutableStateOf(PhotoAccess.of(ctx)) }
    // Refused for good: Android no longer asks, only its own settings help.
    var blocked by rememberSaveable { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        access = PhotoAccess.of(ctx)
        blocked = access == PhotoAccess.NONE && activity != null && !ActivityCompat.shouldShowRequestPermissionRationale(activity, PhotoAccess.permissions()[0])
        // What is waiting could not be told before.
        if (access != PhotoAccess.NONE && uploads.settings.value.on) uploads.change { this } else uploads.refresh()
    }
    // Back from the app's settings: allowed there meanwhile?
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        access = PhotoAccess.of(ctx)
        uploads.refresh()
    }
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.upload_title), onBack, help = "photos")
        ContentColumn(Modifier.verticalScroll(rememberScrollState())) {
            SwitchSetting(R.string.upload_switch, s.on, R.string.upload_switch_text) { on ->
                uploads.change { copy(on = on, since = since ?: today()) }
                if (on && (access != PhotoAccess.ALL || !PhotoAccess.places(ctx))) ask.launch(PhotoAccess.permissions())
            }
            if (s.on) {
                if (access != PhotoAccess.ALL) {
                    Hint(stringResource(if (access == PhotoAccess.NONE) UploadProblem.NO_ACCESS.text else UploadProblem.SOME_ACCESS.text))
                    // "All" after "some" is asked for best in the settings: the question offers to pick more photos first.
                    val settings = blocked || access == PhotoAccess.SOME
                    OutlinedButton(
                        onClick = { if (settings) openAppSettings(ctx) else ask.launch(PhotoAccess.permissions()) },
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    ) { Text(stringResource(if (settings) R.string.action_open_app_settings else R.string.action_allow)) }
                }
                Progress(s, state, access)
                Which(s, access)
            }
        }
    }
}

private fun today(): Long = dayStart(System.currentTimeMillis() / 1000)

/** How many are uploaded and waiting, what is in the way, and the button to go on now. */
@Composable
private fun Progress(s: UploadSettings, state: UploadState, access: PhotoAccess) {
    val ctx = LocalContext.current
    SectionTitle(stringResource(R.string.upload_state), line = true)
    val waiting = state.waiting
    SettingRow(
        plural(R.plurals.upload_done, state.uploaded),
        listOfNotNull(
            if (state.running) stringResource(R.string.upload_running) else null,
            waiting?.let { if (it == 0) stringResource(R.string.upload_none_waiting) else plural(R.plurals.upload_waiting, it) },
            if (state.last > 0) stringResource(R.string.upload_last, dateTime(state.last)) else null,
        ).joinToString("\n"),
    )
    // Missing access is said above.
    val problem = state.problem?.takeIf { !state.running && it != UploadProblem.NO_ACCESS && it != UploadProblem.SOME_ACCESS }
    if (problem != null) SettingRow(stringResource(R.string.upload_problem), listOfNotNull(stringResource(problem.text), state.detail).joinToString("\n"))
    OutlinedButton(
        onClick = ctx.app.photoUploads::now,
        enabled = s.on && !state.running && access != PhotoAccess.NONE,
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    ) { Text(stringResource(R.string.upload_now)) }
}

/** Which photos, to which player, over which network. */
@Composable
private fun Which(s: UploadSettings, access: PhotoAccess) {
    val ctx = LocalContext.current
    val uploads = ctx.app.photoUploads
    val servers by ctx.app.repository.servers.collectAsStateWithLifecycle()
    var folders by remember { mutableStateOf<List<PhoneFolder>?>(null) }
    var choosing by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(access) { folders = uploads.folders() }

    SectionTitle(stringResource(R.string.upload_which), line = true)
    SettingRow(
        stringResource(R.string.upload_folders),
        folderNames(ctx, s, folders.orEmpty()),
        enabled = !folders.isNullOrEmpty(),
        onClick = { choosing = true },
    )
    val now = remember { today() }
    // The day chosen before stays among the choices.
    val since = s.since ?: now
    ChoiceSetting(
        stringResource(R.string.upload_since),
        listOf(now, since, 0L).distinct(),
        since,
        {
            when (it) {
                0L -> stringResource(R.string.upload_since_ever)
                now -> stringResource(R.string.upload_since_today)
                else -> stringResource(R.string.upload_since_day, date(it))
            }
        },
    ) { uploads.change { copy(since = it) } }
    SwitchSetting(R.string.upload_wifi, s.wifiOnly, R.string.upload_wifi_text) { uploads.change { copy(wifiOnly = it) } }
    if (servers.size > 1) {
        ChoiceSetting(
            stringResource(R.string.upload_player),
            listOf(0L) + servers.map { it.id },
            s.server,
            { id -> servers.firstOrNull { it.id == id }?.title ?: stringResource(R.string.upload_player_current) },
        ) { uploads.change { copy(server = it) } }
    }

    val all = folders.orEmpty()
    if (choosing && all.isNotEmpty()) {
        MultiChoiceDialog(
            stringResource(R.string.upload_folders),
            all,
            all.map { it.path }.filter(s::takes).toSet(),
            key = { it.path },
            label = { it.name.ifEmpty { it.path } },
            detail = { "${it.path} · ${it.photos}" },
            onDismiss = { choosing = false },
        ) { paths -> uploads.change { copy(folders = paths.toSet()) } }
    }
}

/** The folders photos are taken from, by name; the camera's unless others were chosen. */
private fun folderNames(ctx: Context, s: UploadSettings, all: List<PhoneFolder>): String {
    val chosen = s.folders
    val names = (chosen?.toList() ?: all.map { it.path }.filter(s::takes)).map { folderName(it).ifEmpty { it } }
    return when {
        names.isNotEmpty() -> names.sorted().joinToString(", ")
        chosen == null -> ctx.getString(R.string.upload_folders_camera)
        else -> ctx.getString(R.string.upload_folders_none)
    }
}
