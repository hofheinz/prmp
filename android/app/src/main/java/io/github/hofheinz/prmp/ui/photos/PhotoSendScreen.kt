package io.github.hofheinz.prmp.ui.photos

import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.keepScreenOn
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.ComputerLink
import io.github.hofheinz.prmp.data.HandoverProblem
import io.github.hofheinz.prmp.data.HandoverSince
import io.github.hofheinz.prmp.data.HandoverState
import io.github.hofheinz.prmp.data.HandoverState.Step
import io.github.hofheinz.prmp.data.LocalNetwork
import io.github.hofheinz.prmp.data.PhotoAccess
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.ConfirmDialog
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.date
import io.github.hofheinz.prmp.ui.help.BESIDE_BAR
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.help.WithHelp
import io.github.hofheinz.prmp.ui.pairing.QrScannerDialog
import io.github.hofheinz.prmp.ui.plural

/** A computer to send photos to; [scanned]: its code was read in this app, not in another one that opened this one. */
data class ComputerOffer(val link: ComputerLink, val scanned: Boolean)

/**
 * Sending photos of this device straight to the library on a computer that
 * shows a code for it. It needs no player, and so stands beside the app's
 * navigation. An [offer] is taken up once ([onOffer]); one from outside of
 * the app, where any page may make a link, only if the user agrees.
 */
@Composable
fun PhotoSendScreen(offer: ComputerOffer?, onOffer: () -> Unit, onBack: () -> Unit) {
    val ctx = LocalContext.current
    val handover = ctx.app.photoHandover
    val state by handover.state.collectAsStateWithLifecycle()
    val s = state

    // Android 17+ asks about the local network, every version about the photos.
    var next by remember { mutableStateOf<ComputerLink?>(null) }
    fun go(link: ComputerLink) {
        next = null
        handover.open(link)
    }
    val permission = rememberPhotoPermission { access ->
        val link = next
        when {
            // Also without the permission: then it says what is missing.
            link != null -> go(link)
            access != PhotoAccess.NONE && handover.state.value?.problem == HandoverProblem.NO_ACCESS -> handover.again()
        }
    }
    fun askPhotos(link: ComputerLink) {
        next = link
        if (permission.access == PhotoAccess.ALL && PhotoAccess.places(ctx)) go(link) else permission.ask()
    }
    val askNetwork = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { next?.let(::askPhotos) }
    fun connect(link: ComputerLink) {
        next = link
        if (LocalNetwork.missing(ctx)) askNetwork.launch(LocalNetwork.PERMISSION) else askPhotos(link)
    }

    var asked by remember { mutableStateOf<ComputerLink?>(null) }
    LaunchedEffect(offer) {
        if (offer == null) return@LaunchedEffect
        if (offer.scanned) connect(offer.link) else asked = offer.link
        onOffer()
    }
    asked?.let { link ->
        ConfirmDialog(
            stringResource(R.string.send_ask_title),
            stringResource(R.string.send_ask_text, link.name, link.hosts.joinToString(", ")),
            stringResource(R.string.pair_connect),
            onDismiss = { asked = null },
        ) { connect(link) }
    }

    var scanning by rememberSaveable { mutableStateOf(false) }
    var notCode by rememberSaveable { mutableStateOf(false) }
    val scan = {
        notCode = false
        scanning = true
    }
    if (scanning) {
        QrScannerDialog(
            onResult = { text ->
                scanning = false
                val link = ComputerLink.parse(text)
                if (link == null) notCode = true else connect(link)
            },
            onDismiss = { scanning = false },
        )
    }

    // The computer is told how it goes only while someone looks, or something is under way.
    LifecycleStartEffect(handover) {
        handover.shown(true)
        onStopOrDispose { handover.shown(false) }
    }
    var ending by rememberSaveable { mutableStateOf(false) }
    val leave = {
        handover.close()
        onBack()
    }
    val back = { if (s?.step == Step.SENDING && s.busy) ending = true else leave() }
    BackHandler(onBack = back)
    if (ending && s?.busy == true) {
        ConfirmDialog(
            stringResource(R.string.send_end_title),
            stringResource(R.string.send_end_text),
            stringResource(R.string.action_end),
            onDismiss = { ending = false },
            onConfirm = leave,
        )
    }

    WithHelp { help ->
        Column(if (s?.busy == true) Modifier.fillMaxSize().keepScreenOn() else Modifier.fillMaxSize()) {
            AppBar(stringResource(R.string.send_title), back) { HelpAction("photo-libraries", help) }
            ContentColumn(Modifier.windowInsetsPadding(BESIDE_BAR).verticalScroll(rememberScrollState())) {
                if (notCode) {
                    Text(stringResource(R.string.send_not_code), Modifier.padding(horizontal = 16.dp, vertical = 8.dp), color = MaterialTheme.colorScheme.error)
                }
                if (s == null) {
                    Beginning(scan)
                } else {
                    Sending(s, permission, scan, onDone = leave)
                }
            }
        }
    }
}

/** Before a code was read: what to do. */
@Composable
private fun Beginning(onScan: () -> Unit) {
    Text(stringResource(R.string.send_intro), Modifier.padding(16.dp))
    listOf(R.string.send_step_1, R.string.send_step_2, R.string.send_step_3).forEachIndexed { i, text ->
        Point(stringResource(text), "${i + 1}.")
    }
    ScanButton(onScan)
}

@Composable
private fun ScanButton(onScan: () -> Unit) {
    Button(onClick = onScan, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
        Icon(Icons.Filled.QrCodeScanner, null)
        Spacer(Modifier.size(8.dp))
        Text(stringResource(R.string.pair_scan))
    }
}

/** How it goes with the computer whose code was read, and what the user can do. */
@Composable
private fun Sending(s: HandoverState, permission: PhotoPermission, onScan: () -> Unit, onDone: () -> Unit) {
    val handover = LocalContext.current.app.photoHandover
    Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(stringResource(R.string.send_to, s.link.name), style = MaterialTheme.typography.titleLarge)
        if (s.problem == null) {
            Text(progressText(s), Modifier.semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.bodyLarge)
        }
        val part = when (s.step) {
            Step.COMPARING -> if (s.photos == 0) null else s.compared.toFloat() / s.photos
            Step.SENDING -> (s.sent + s.refused).toFloat() / s.missing.coerceAtLeast(1)
            else -> null
        }
        if (s.busy) {
            if (part == null) LinearProgressIndicator(Modifier.fillMaxWidth()) else LinearProgressIndicator({ part }, Modifier.fillMaxWidth())
        }
        if (s.waiting) Text(stringResource(R.string.send_waiting), color = MaterialTheme.colorScheme.error)
        if (s.step == Step.SENDING && s.busy) Hint(stringResource(R.string.send_leave_open), inset = false)
        if (s.step == Step.DONE && s.refused > 0 && s.sent > 0) Hint(plural(R.plurals.send_refused, s.refused), inset = false)
    }
    val problem = s.problem
    if (problem != null) {
        if (problem == HandoverProblem.NO_ACCESS) {
            PermissionHint(permission)
        } else {
            Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(stringResource(problem.text), color = MaterialTheme.colorScheme.error)
                s.detail?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            }
            FlowRow {
                ScanButton(onScan)
                if (problem.again) {
                    OutlinedButton(onClick = handover::again, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                        Text(stringResource(R.string.action_retry))
                    }
                }
            }
        }
        return
    }
    when (s.step) {
        Step.READY -> Button(onClick = handover::send, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) { Text(stringResource(R.string.send_send)) }
        Step.DONE -> Button(onClick = onDone, modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) { Text(stringResource(R.string.action_done)) }
        else -> {}
    }
    if (permission.access == PhotoAccess.SOME) PermissionHint(permission)
    if (s.step != Step.CONNECTING) WhichToSend(permission.access, enabled = s.step != Step.SENDING)
}

@Composable
private fun progressText(s: HandoverState): String = when (s.step) {
    Step.CONNECTING -> stringResource(R.string.send_connecting)
    Step.COMPARING -> stringResource(R.string.send_comparing, s.compared, s.photos)
    Step.READY -> plural(R.plurals.send_missing, s.missing)
    Step.SENDING -> stringResource(R.string.send_sending, s.sent + s.refused, s.missing)
    Step.DONE -> when {
        s.photos == 0 -> stringResource(R.string.send_none)
        s.missing == 0 -> stringResource(R.string.send_all_there)
        s.sent == 0 -> plural(R.plurals.send_refused, s.refused)
        else -> plural(R.plurals.send_done, s.sent)
    }
}

/** Which photos: from which folders, and from when on. */
@Composable
private fun WhichToSend(access: PhotoAccess, enabled: Boolean) {
    val app = LocalContext.current.app
    val upload by app.photoUploads.settings.collectAsStateWithLifecycle()
    val since by app.photoHandover.since.collectAsStateWithLifecycle()
    SectionTitle(stringResource(R.string.upload_which), line = true)
    // (Uploading from now on, or from the beginning on, says nothing that is not among the others.)
    val day = upload.since?.takeIf { it > 0 }
    ChoiceSetting(
        stringResource(R.string.upload_since),
        HandoverSince.entries.filter { it != HandoverSince.UPLOAD || day != null },
        if (since == HandoverSince.UPLOAD && day == null) (if (upload.since == null) HandoverSince.MONTH else HandoverSince.EVER) else since,
        {
            when (it) {
                HandoverSince.TODAY -> stringResource(R.string.upload_since_today)
                HandoverSince.WEEK -> stringResource(R.string.send_since_week)
                HandoverSince.MONTH -> stringResource(R.string.send_since_month)
                HandoverSince.UPLOAD -> stringResource(R.string.send_since_upload, date(day ?: 0))
                HandoverSince.EVER -> stringResource(R.string.upload_since_ever)
            }
        },
        enabled = enabled,
    ) { app.photoHandover.choose(it) }
    PhoneFolders(upload, access, enabled) { app.photoHandover.choose() }
}
