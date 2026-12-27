package io.github.hofheinz.prmp.ui.settings

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLocale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AssignedKey
import io.github.hofheinz.prmp.api.KeyAction
import io.github.hofheinz.prmp.api.KeyChoice
import io.github.hofheinz.prmp.api.LearntKey
import io.github.hofheinz.prmp.api.NamedText
import io.github.hofheinz.prmp.api.RemoteKeys
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.detailsLanguage
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceChips
import io.github.hofheinz.prmp.ui.components.ChoiceRow
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.KeptBox
import io.github.hofheinz.prmp.ui.components.QueryField
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SettingRow
import io.github.hofheinz.prmp.ui.components.matching
import io.github.hofheinz.prmp.ui.components.searchWords
import java.text.NumberFormat
import kotlinx.coroutines.launch

/** Behind a key's name: holding it down. */
internal const val LONG = "_long"

/** Gives a key its own function back. */
internal const val USUAL = "usual"

/** What the waiting times can be set to here, in seconds. */
private val NUMBER_WAITS = listOf(1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0)
private val LONG_PRESSES = listOf(0.4, 0.5, 0.6, 0.8, 1.0, 1.5)

/** Lists longer than this can be searched. */
private const val SEARCH_FROM = 12

/** The name an [action] has without its value. */
internal fun actionName(action: String): String = action.substringBefore(':')

/** The value of an [action], if it has one. */
internal fun actionValue(action: String): String? = action.substringAfter(':', "").ifEmpty { null }

/** The actions of [group] to choose from: what the player has, and what is [chosen] already. */
internal fun shownActions(k: RemoteKeys, group: String, chosen: String?): List<KeyAction> =
    k.actions.filter { it.group == group && it.name != USUAL && (it.available || it.name == chosen?.let(::actionName)) }

/** One line of the list of functions: [set] is assigned at a tap, or [asks] for its value first. */
internal data class FunctionRow(val text: String, val set: String, val chosen: Boolean, val asks: KeyAction? = null, val detail: String? = null)

/** The functions of [group] as the list shows them; [now]: what the key does now. */
internal fun functionRows(k: RemoteKeys, group: String, now: AssignedKey?): List<FunctionRow> =
    shownActions(k, group, now?.action).flatMap { a ->
        val chosen = now?.takeIf { actionName(it.action) == a.name }
        val each = a.each?.map { FunctionRow(it.text, it.name, it.text == chosen?.text) }
        when {
            each == null -> listOf(FunctionRow(a.list, a.name, chosen != null, a.takeIf { it.value != null }, chosen?.text?.takeIf { it != a.list }))
            // What it does now is no longer among them: a page that was removed.
            chosen != null && each.none { it.chosen } -> each.filter { it.set != chosen.action } + FunctionRow(chosen.text, chosen.action, true)
            else -> each
        }
    }

/** Those of [all] whose text has every word of [query]. */
internal fun found(all: List<KeyChoice>, query: String): List<KeyChoice> = all.matching(searchWords(query)) { listOf(it.text) }

/** The number typed for an action's value, or null if it cannot be one ([min] to [max]). */
internal fun numberIn(text: String, min: Long, max: Long): Long? = text.trim().toLongOrNull()?.takeIf { it in min..max }

/** The keys of remote controls in the Settings: what is assigned, and the way to their screen. */
@Composable
internal fun RemoteKeysSetting(onOpen: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val keys by repo.keys.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { repo.refreshKeys() }
    val assigned = keys?.assigned?.joinToString(", ") { "${it.keyText}: ${it.text}" }
    SettingRow(
        stringResource(R.string.keys_title),
        more = { if (assigned != null) Text(assigned.ifEmpty { stringResource(R.string.keys_none) }, maxLines = 3, overflow = TextOverflow.Ellipsis) },
        onClick = onOpen,
    )
}

/** What the keys of remote controls do: the list, one key's functions, and how long the player waits. */
@Composable
fun RemoteKeysScreen(onBack: () -> Unit) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    val keys by repo.keys.collectAsStateWithLifecycle()
    // The key being set, what it is called, and whether for holding it down.
    var key by rememberSaveable { mutableStateOf<String?>(null) }
    var label by rememberSaveable { mutableStateOf("") }
    var long by rememberSaveable { mutableStateOf(false) }
    val list = rememberScrollState()
    val open = key
    BackHandler(enabled = open != null) { key = null }
    Column(Modifier.fillMaxSize()) {
        AppBar(if (open == null) stringResource(R.string.keys_title) else label, { if (open == null) onBack() else key = null }, help = "remote-keys")
        KeptBox(keys, repo::refreshKeys) { k ->
            if (open == null) {
                AssignedKeys(k, list) { name, text, held ->
                    key = name
                    label = text
                    long = held
                }
            } else {
                KeyFunctions(k, open, long, { long = it }) { action ->
                    scope.launch { repo.changeKeys(mapOf((if (long) open + LONG else open) to action)) }
                }
            }
        }
    }
}

/** The keys with a function of their own, and the ways to another one: [onOpen] with its name, what it is called, and whether for holding it down. */
@Composable
private fun AssignedKeys(k: RemoteKeys, scroll: ScrollState, onOpen: (String, String, Boolean) -> Unit) {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    var learning by rememberSaveable { mutableStateOf(false) }
    var choosing by rememberSaveable { mutableStateOf(false) }
    ContentColumn(Modifier.verticalScroll(scroll)) {
        Hint(stringResource(R.string.keys_text))
        FlowRow(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { learning = true }) { Text(stringResource(R.string.keys_press)) }
            OutlinedButton(onClick = { choosing = true }) { Text(stringResource(R.string.keys_choose)) }
        }
        if (k.assigned.isEmpty()) EmptyText(stringResource(R.string.keys_none))
        val config = stringResource(R.string.keys_by_config)
        for (a in k.assigned) SettingRow(a.keyText, if (a.by == "config") "${a.text} ($config)" else a.text) { onOpen(a.of, a.ofText, a.long) }
        WaitingTimes(k) { number, press -> scope.launch { repo.changeKeys(numberWait = number, longPress = press) } }
        if (k.remotes.isNotEmpty()) Hint(stringResource(R.string.keys_remotes, k.remotes.joinToString(", ")), Modifier.padding(top = 12.dp))
        Spacer(Modifier.height(24.dp))
    }
    if (learning) {
        LearnKeyDialog({ learning = false }) { l ->
            learning = false
            onOpen(l.of, l.ofText, l.long)
        }
    }
    if (choosing) {
        KeyDialog(k.keys, null, { choosing = false }) { n ->
            choosing = false
            onOpen(n.name, n.text, false)
        }
    }
}

/** How long digits wait for more, and how long a long press is. */
@Composable
private fun WaitingTimes(k: RemoteKeys, onSet: (numberWait: Double?, longPress: Double?) -> Unit) {
    val seconds: @Composable (Double) -> String = { s ->
        stringResource(R.string.keys_seconds, NumberFormat.getInstance(LocalLocale.current.platformLocale).format(s))
    }
    SectionTitle(stringResource(R.string.keys_times), line = true)
    ChoiceSetting(
        stringResource(R.string.keys_number_wait),
        (NUMBER_WAITS + k.numberWait).distinct().sorted(),
        k.numberWait,
        seconds,
        stringResource(R.string.keys_number_wait_text),
    ) { onSet(it, null) }
    ChoiceSetting(
        stringResource(R.string.keys_long_press),
        (LONG_PRESSES + k.longPress).distinct().sorted(),
        k.longPress,
        seconds,
        stringResource(R.string.keys_long_press_text),
    ) { onSet(null, it) }
}

/** What [key] does, pressed or held down ([long]): every action there is, by group; [onSet] with the one chosen. */
@Composable
private fun KeyFunctions(k: RemoteKeys, key: String, long: Boolean, onLong: (Boolean) -> Unit, onSet: (String) -> Unit) {
    val now = k.of(if (long) key + LONG else key)
    var asking by remember(key, long) { mutableStateOf<KeyAction?>(null) }
    ContentColumn {
        LazyColumn(Modifier.fillMaxSize()) {
            item {
                ChoiceChips(listOf(false, true), long, { stringResource(if (it) R.string.keys_long else R.string.keys_short) }, onPick = onLong)
                if (long) Hint(stringResource(R.string.keys_long_text))
            }
            val row = Modifier.padding(horizontal = 16.dp)
            item { ChoiceRow(stringResource(R.string.keys_usual), now == null || now.action == USUAL, row) { onSet(USUAL) } }
            for (g in k.groups) {
                val rows = functionRows(k, g.name, now)
                if (rows.isEmpty()) continue
                item { SectionTitle(g.text) }
                items(rows, key = { it.set }) { r ->
                    // "…": something is asked for first.
                    ChoiceRow(if (r.asks == null) r.text else r.text + "…", r.chosen, row, r.detail) { if (r.asks == null) onSet(r.set) else asking = r.asks }
                }
            }
            item { Spacer(Modifier.height(24.dp)) }
        }
    }
    asking?.let { a ->
        val old = now?.action?.takeIf { actionName(it) == a.name }
        ValueDialog(k, a, old, { asking = null }) { v ->
            asking = null
            onSet(if (v == null) a.name else "${a.name}:$v")
        }
    }
}

/** The value of [a]: a number typed, or one out of the player's list; [old]: the action as it is assigned now. */
@Composable
private fun ValueDialog(k: RemoteKeys, a: KeyAction, old: String?, onDismiss: () -> Unit, onPick: (String?) -> Unit) {
    val v = a.value ?: return
    if (v.kind == "number") {
        var text by rememberSaveable { mutableStateOf(old?.let(::actionValue) ?: v.usual?.toString().orEmpty()) }
        val n = numberIn(text, v.min, v.max)
        AlertDialog(
            onDismissRequest = onDismiss,
            title = { Text(a.list) },
            text = {
                OutlinedTextField(
                    text,
                    { text = it },
                    singleLine = true,
                    isError = text.isNotBlank() && n == null,
                    supportingText = { Text(stringResource(R.string.keys_number_range, v.min, v.max, v.unit).trim()) },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                )
            },
            confirmButton = {
                TextButton(enabled = n != null || (text.isBlank() && !v.needed), onClick = { onPick(n?.toString()) }) {
                    Text(stringResource(R.string.action_ok))
                }
            },
            dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
        )
        return
    }
    // Without a value, too, if the action does something then.
    val without = if (v.needed) emptyList() else listOf(KeyChoice("", a.text))
    val all = k.choices[v.of].orEmpty()
    ListDialog(a.list, without, all, old?.let { actionValue(it).orEmpty() }, onDismiss) { onPick(it.ifEmpty { null }) }
}

/** One out of a list that may be long, with a search then; [first] stays at the top. */
@Composable
private fun ListDialog(title: String, first: List<KeyChoice>, all: List<KeyChoice>, selected: String?, onDismiss: () -> Unit, onPick: (String) -> Unit) {
    var query by rememberSaveable { mutableStateOf("") }
    val shown = first.filter { query.isBlank() } + found(all, query)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column {
                if (all.size > SEARCH_FROM) QueryField(query, { query = it }, stringResource(R.string.action_search), inset = false) {}
                if (shown.isEmpty()) EmptyText(stringResource(if (all.isEmpty()) R.string.keys_nothing_there else R.string.search_no_matches))
                LazyColumn(Modifier.heightIn(max = 420.dp)) {
                    items(shown) { c -> ChoiceRow(c.text, c.value.equals(selected, ignoreCase = true)) { onPick(c.value) } }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** One of the [keys]; with [none], also none of them (an empty name). */
@Composable
internal fun KeyDialog(keys: List<NamedText>, none: String?, onDismiss: () -> Unit, selected: String? = null, onPick: (NamedText) -> Unit) {
    val first = listOfNotNull(none?.let { KeyChoice("", it) })
    ListDialog(stringResource(R.string.keys_choose), first, keys.map { KeyChoice(it.name, it.text) }, selected, onDismiss) { name ->
        onPick(keys.firstOrNull { it.name == name } ?: NamedText(""))
    }
}

/** Waits for a key on a remote control; [onKey] with the one pressed. */
@Composable
internal fun LearnKeyDialog(onDismiss: () -> Unit, onKey: (LearntKey) -> Unit) {
    val repo = LocalContext.current.app.repository
    // Waits again with each try.
    var tries by rememberSaveable { mutableIntStateOf(0) }
    var waiting by remember { mutableStateOf(true) }
    LaunchedEffect(tries) {
        waiting = true
        var learnt: LearntKey? = null
        val asked = repo.exec { learnt = learnKey(detailsLanguage()) }
        val l = learnt
        when {
            l?.key != null -> onKey(l)
            asked -> waiting = false
            else -> onDismiss()
        }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.keys_press)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
                Text(stringResource(if (waiting) R.string.keys_learn_text else R.string.keys_learn_none))
                if (waiting) LinearProgressIndicator(Modifier.fillMaxWidth())
            }
        },
        confirmButton = {
            if (!waiting) TextButton(onClick = { tries++ }) { Text(stringResource(R.string.action_retry)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
