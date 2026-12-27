package io.github.hofheinz.prmp.ui.help

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** Checks the help texts in `assets/help`: complete, parseable and linked correctly. */
class HelpTest {
    private val root = File("src/main/assets/help")
    private val languages = listOf("en", "de")

    private fun topics(lang: String) =
        File(root, lang).listFiles { f -> f.name.endsWith(".md") }.orEmpty().map { it.name.removeSuffix(".md") }.toSortedSet()

    @Test
    fun parser() {
        val d = HelpText.parse("# Title\n\nSome **bold** and [a link](other).\nMore *Auto*.\n\n## Part\n- one\n  continued\n- two [x](y)\n")
        assertEquals("Title", d.title)
        assertEquals(4, d.blocks.size)
        assertEquals(HelpText.Block.Heading("Part"), d.blocks[1])
        assertEquals(
            listOf(HelpText.Span.Text("Some "), HelpText.Span.Bold("bold"), HelpText.Span.Text(" and "), HelpText.Span.Link("a link", "other"), HelpText.Span.Text(". More "), HelpText.Span.Italic("Auto"), HelpText.Span.Text(".")),
            (d.blocks[0] as HelpText.Block.Para).spans,
        )
        assertEquals(listOf(HelpText.Span.Text("one continued")), (d.blocks[2] as HelpText.Block.Bullet).spans)
        assertEquals(listOf("other", "y"), d.links)
    }

    @Test
    fun sameTopicsInEveryLanguage() {
        val en = topics("en")
        assertTrue(Help.INDEX in en)
        for (l in languages) assertEquals("topics in $l", en, topics(l))
    }

    @Test
    fun everyPageParsesAndLinksExist() {
        for (l in languages) {
            val all = topics(l)
            for (t in all) {
                val d = HelpText.parse(File(root, "$l/$t.md").readText())
                assertTrue("$l/$t has a title", d.title.isNotBlank())
                assertTrue("$l/$t has text", d.blocks.isNotEmpty())
                for (link in d.links) {
                    assertTrue("$l/$t links to missing topic $link", link.startsWith("https://") || link in all)
                }
            }
            // Every page can be reached from the index.
            val seen = mutableSetOf(Help.INDEX)
            val todo = ArrayDeque(listOf(Help.INDEX))
            while (todo.isNotEmpty()) {
                for (n in HelpText.parse(File(root, "$l/${todo.removeFirst()}.md").readText()).links) {
                    if (n in all && seen.add(n)) todo.add(n)
                }
            }
            assertEquals("pages reachable from the $l index", all, seen.toSortedSet())
        }
    }

    /** Markup the renderer would show as it is, or merge into the paragraph before. */
    @Test
    fun noUnsupportedMarkup() {
        for (l in languages) {
            for (t in topics(l)) {
                val text = File(root, "$l/$t.md").readText()
                for ((i, line) in text.lines().withIndex()) {
                    val at = "$l/$t.md:${i + 1}"
                    assertTrue("$at: nested list", !Regex("""^\s+[-*] """).containsMatchIn(line))
                    assertTrue("$at: numbered list", !Regex("""^\s*\d+[.)] """).containsMatchIn(line))
                    assertTrue("$at: code", '`' !in line)
                    assertTrue("$at: link inside bold", !Regex("""\*\*\[[^\]]*]\(""").containsMatchIn(line))
                }
                val spans = HelpText.parse(text).blocks.flatMap {
                    when (it) {
                        is HelpText.Block.Para -> it.spans
                        is HelpText.Block.Bullet -> it.spans
                        is HelpText.Block.Heading -> listOf(HelpText.Span.Text(it.text))
                    }
                }
                for (s in spans.filterIsInstance<HelpText.Span.Text>()) {
                    assertTrue("$l/$t: stray * in \"${s.text}\"", '*' !in s.text)
                }
            }
        }
    }

    @Test
    fun everyHelpButtonHasAPage() {
        // HelpAction("topic"), and the top bar's help = "topic" or if (…) "one" else "other".
        val used = Regex("""(?:HelpAction\(\s*|\bhelp = )(?:if\s*\(.*?\)\s*)?"([^"]+)"(?:\s*else\s*"([^"]+)")?""")
        val topics = topics("en")
        var count = 0
        File("src/main/java").walk().filter { it.extension == "kt" }.forEach { f ->
            for (m in used.findAll(f.readText())) {
                for (t in m.groupValues.drop(1).filter { it.isNotEmpty() }) {
                    count++
                    assertTrue("${f.name} uses help topic $t, which has no page", t in topics)
                }
            }
        }
        assertTrue("help buttons found", count > 10)
    }
}
