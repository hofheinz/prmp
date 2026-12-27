package io.github.hofheinz.prmp.ui.help

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.HelpOutline
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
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
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar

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

/** The help button for a screen's top bar. */
@Composable
fun HelpAction(topic: String) {
    val nav = LocalNavigator.current
    IconButton(onClick = { nav.help(topic) }) {
        Icon(Icons.AutoMirrored.Filled.HelpOutline, stringResource(R.string.help))
    }
}

/** The help on [topic] (`assets/help/LANG/TOPIC.md` in the app's language, else English, else the index); links open other topics or the browser. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HelpScreen(topic: String, onBack: () -> Unit) {
    val ctx = LocalContext.current
    val nav = LocalNavigator.current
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
                ) { if (s.target.startsWith("https://")) uri.openUri(s.target) else nav.help(s.target) },
            ) { append(s.text) }
        }
    }
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(doc?.title ?: stringResource(R.string.help)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(
                Modifier.widthIn(max = 760.dp).fillMaxSize(),
                contentPadding = PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(doc?.blocks.orEmpty()) { b ->
                    when (b) {
                        is HelpText.Block.Heading -> Text(
                            b.text,
                            style = MaterialTheme.typography.titleMedium,
                            color = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.padding(top = 8.dp),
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
                        TextButton(onClick = { nav.help(Help.INDEX) }) {
                            Icon(Icons.AutoMirrored.Filled.HelpOutline, null, Modifier.padding(end = 8.dp))
                            Text(stringResource(R.string.help_all_topics))
                        }
                    }
                }
            }
        }
    }
}
