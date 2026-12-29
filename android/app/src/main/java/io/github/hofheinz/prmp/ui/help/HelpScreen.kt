package io.github.hofheinz.prmp.ui.help

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.HelpOutline
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.data.readText
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ContentColumn

/** Help topics in the app's language (English if there is none). */
object Help {
    const val INDEX = "index"

    fun language(ctx: Context): String {
        val l = ctx.resources.configuration.locales[0].language
        return if (runCatching { ctx.assets.list("help/$l") }.getOrNull().isNullOrEmpty()) "en" else l
    }

    fun load(ctx: Context, topic: String): HelpText.Doc? {
        val safe = topic.takeIf { Regex("[a-z0-9-]+").matches(it) } ?: return null
        for (lang in listOf(language(ctx), "en")) {
            val text = runCatching { ctx.assets.open("help/$lang/$safe.md").bufferedReader().use { it.readText() } }.getOrNull()
            if (text != null) return HelpText.parse(text)
        }
        return null
    }
}

/** The help button for a screen's top bar: [onOpen] shows [topic]. */
@Composable
fun HelpAction(topic: String, onOpen: (String) -> Unit = LocalNavigator.current::help) {
    IconButton(onClick = { onOpen(topic) }) {
        Icon(Icons.AutoMirrored.Filled.HelpOutline, stringResource(R.string.help))
    }
}

/**
 * The help on [topic] (`assets/help/LANG/TOPIC.md` in the app's language,
 * else English, else the index); links open other topics ([onTopic]) or the
 * browser.
 */
@Composable
fun HelpScreen(topic: String, onBack: () -> Unit, onTopic: (String) -> Unit = LocalNavigator.current::help) {
    val ctx = LocalContext.current
    val uri = LocalUriHandler.current
    val doc = remember(topic) { Help.load(ctx, topic) ?: Help.load(ctx, Help.INDEX) }
    val linkColor = MaterialTheme.colorScheme.primary
    fun text(spans: List<HelpText.Span>): AnnotatedString = buildAnnotatedString {
        for (s in spans) when (s) {
            is HelpText.Span.Text -> append(s.text)
            is HelpText.Span.Bold -> withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(s.text) }
            is HelpText.Span.Italic -> withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { append(s.text) }
            is HelpText.Span.Link -> withLink(
                LinkAnnotation.Clickable(
                    s.target,
                    TextLinkStyles(SpanStyle(color = linkColor, textDecoration = TextDecoration.Underline)),
                ) { if (s.target.startsWith("https://")) uri.openUri(s.target) else onTopic(s.target) },
            ) { append(s.text) }
        }
    }
    Column(Modifier.fillMaxSize()) {
        AppBar(doc?.title ?: stringResource(R.string.help), onBack)
        ContentColumn {
            LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(doc?.blocks.orEmpty()) { b ->
                    when (b) {
                        is HelpText.Block.Heading -> Text(
                            b.text,
                            style = MaterialTheme.typography.titleMedium,
                            color = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.padding(top = 8.dp).semantics { heading() },
                        )
                        is HelpText.Block.Para -> Text(text(b.spans), style = MaterialTheme.typography.bodyLarge)
                        is HelpText.Block.Bullet -> Row {
                            Text("•  ", style = MaterialTheme.typography.bodyLarge)
                            Text(text(b.spans), style = MaterialTheme.typography.bodyLarge)
                        }
                    }
                }
                if (topic != Help.INDEX) {
                    item {
                        TextButton(onClick = { onTopic(Help.INDEX) }) {
                            Icon(Icons.AutoMirrored.Filled.HelpOutline, null, Modifier.padding(end = 8.dp))
                            Text(stringResource(R.string.help_all_topics))
                        }
                    }
                }
            }
        }
    }
}

/**
 * [content] of a screen beside the app's navigation, which has the help on
 * top of it instead: [content] opens a topic with what it is given.
 */
@Composable
fun WithHelp(content: @Composable (open: (String) -> Unit) -> Unit) {
    // The topics opened, the last one shown.
    var topics by rememberSaveable { mutableStateOf(emptyList<String>()) }
    val open = { topic: String -> topics = topics + topic }
    val topic = topics.lastOrNull()
    if (topic == null) return content(open)
    val back = { topics = topics.dropLast(1) }
    BackHandler(onBack = back)
    Box(Modifier.windowInsetsPadding(BESIDE_BAR)) { HelpScreen(topic, onBack = back, onTopic = open) }
}

/** The parts of the window such a screen keeps clear of below its top bar. */
val BESIDE_BAR: WindowInsets
    @Composable get() = WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom)
