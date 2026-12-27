package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.SearchOff
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import java.text.Normalizer
import java.util.Locale

private val MARKS = Regex("\\p{Mn}+")
private val SPACES = Regex("\\s+")

/** [s] for matching: lower case, without accents ("Café" → "cafe", "ß" → "ss"). */
fun searchFold(s: String): String =
    Normalizer.normalize(s, Normalizer.Form.NFD).replace(MARKS, "").lowercase(Locale.ROOT).replace("ß", "ss")

/** The words of a search, folded; none for a blank one. */
fun searchWords(query: String): List<String> = searchFold(query).split(SPACES).filter { it.isNotEmpty() }

/** Whether each of [words] is found in one of [fields] (all of them for no words). */
fun matchesWords(words: List<String>, vararg fields: String?): Boolean {
    if (words.isEmpty()) return true
    val text = fields.filterNotNull().joinToString("\n") { searchFold(it) }
    return words.all { text.contains(it) }
}

/** [items] whose [fields] hold every word of [words]. */
fun <T> List<T>.matching(words: List<String>, fields: (T) -> List<String?>): List<T> =
    if (words.isEmpty()) this else filter { matchesWords(words, *fields(it).toTypedArray()) }

/**
 * The filter of a list view: a search button in the top bar opens a field
 * above the list, and the list shows what has every word typed, in any
 * order, ignoring case and accents. Closing the field shows all again.
 */
@Stable
class ListSearch(open: Boolean = false, query: String = "") {
    var open by mutableStateOf(open)
    var query by mutableStateOf(query)

    /** The words to filter by: none while closed. */
    val words: List<String> get() = if (open) searchWords(query) else emptyList()

    /** Whether something is being filtered out. */
    val active: Boolean get() = words.isNotEmpty()

    /** Open the field, or close it and forget the query. */
    fun toggle() {
        open = !open
        if (!open) query = ""
    }

    companion object {
        /** Keeps [open] and [query] across configuration changes and process death. */
        val Saver = listSaver<ListSearch, Any>(
            save = { listOf(it.open, it.query) },
            restore = { ListSearch(it[0] as Boolean, it[1] as String) },
        )
    }
}

/** A [ListSearch] that survives rotation; closed and empty at first. */
@Composable
fun rememberListSearch(): ListSearch = rememberSaveable(saver = ListSearch.Saver) { ListSearch() }

/** The top-bar button that opens and closes [search]. */
@Composable
fun SearchAction(search: ListSearch) {
    IconButton(onClick = search::toggle) {
        if (search.open) Icon(Icons.Filled.SearchOff, stringResource(R.string.action_search_close))
        else Icon(Icons.Filled.Search, stringResource(R.string.action_search))
    }
}

/**
 * A field for a search, in one line: [hint] says what is searched, the
 * keyboard's search key does [onSearch]. The cross at its end empties it;
 * with [onClear] it is always there and does that instead. [inset] is
 * false in a top bar.
 */
@Composable
fun QueryField(
    value: String,
    onChange: (String) -> Unit,
    hint: String,
    modifier: Modifier = Modifier,
    onClear: (() -> Unit)? = null,
    inset: Boolean = true,
    onSearch: () -> Unit,
) = OutlinedTextField(
    value = value,
    onValueChange = { onChange(it.take(200)) },
    placeholder = { Text(hint, maxLines = 1, overflow = TextOverflow.Ellipsis) },
    leadingIcon = { Icon(Icons.Filled.Search, null) },
    trailingIcon = {
        if (onClear != null || value.isNotEmpty()) {
            IconButton(onClick = onClear ?: { onChange("") }) { Icon(Icons.Filled.Close, stringResource(R.string.search_clear)) }
        }
    },
    singleLine = true,
    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
    keyboardActions = KeyboardActions(onSearch = { onSearch() }),
    modifier = modifier.fillMaxWidth().padding(horizontal = if (inset) 16.dp else 0.dp, vertical = 4.dp),
)

/** The field of [search] when it is open, focused at once; [hint] says what it searches. */
@Composable
fun SearchField(search: ListSearch, hint: String, modifier: Modifier = Modifier) {
    if (!search.open) return
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) { if (search.query.isEmpty()) focus.requestFocus() }
    QueryField(
        search.query,
        { search.query = it },
        hint,
        modifier.focusRequester(focus),
        onClear = { if (search.query.isEmpty()) search.toggle() else search.query = "" },
    ) { keyboard?.hide() }
}

/** Shown instead of a list when the search left nothing. */
@Composable
fun NoMatches(modifier: Modifier = Modifier) {
    Text(
        stringResource(R.string.search_no_matches),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = modifier.padding(24.dp),
    )
}
