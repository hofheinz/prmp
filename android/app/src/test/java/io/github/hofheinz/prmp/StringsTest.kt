package io.github.hofheinz.prmp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

/**
 * Checks the `strings.xml` of each language: every one has the same texts and
 * plurals, with the same placeholders, so a translation cannot drop a
 * count or a name, and every plural has its "other" form.
 */
class StringsTest {
    private val languages = mapOf("en" to "values", "de" to "values-de")

    /**
     * A text's placeholders, "%1$s", "%2$d", "%3$02d": not "%%", and not a
     * percent sign before a space ("100 % wide" in a text shown as it is).
     */
    private fun placeholders(text: String): Set<String> =
        Regex("""%(\d+\$)?[-#+0,(]*\d*(\.\d+)?[a-zA-Z]""").findAll(text.replace("%%", "")).map { it.value }.toSet()

    private class Res(val strings: Map<String, String>, val plurals: Map<String, Map<String, String>>)

    private fun read(dir: String): Res {
        val doc = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(File("src/main/res/$dir/strings.xml"))
        val strings = mutableMapOf<String, String>()
        val plurals = mutableMapOf<String, Map<String, String>>()
        val nodes = doc.documentElement.childNodes
        for (i in 0 until nodes.length) {
            val e = nodes.item(i) as? Element ?: continue
            if (e.getAttribute("translatable") == "false") continue
            when (e.tagName) {
                "string" -> strings[e.getAttribute("name")] = e.textContent
                "plurals" -> {
                    val items = e.getElementsByTagName("item")
                    plurals[e.getAttribute("name")] =
                        (0 until items.length).map { items.item(it) as Element }.associate { it.getAttribute("quantity") to it.textContent }
                }
            }
        }
        return Res(strings, plurals)
    }

    private val res = languages.mapValues { read(it.value) }

    @Test
    fun sameNamesInEveryLanguage() {
        val en = res.getValue("en")
        for ((lang, r) in res) {
            assertEquals("texts in $lang", en.strings.keys.toSortedSet(), r.strings.keys.toSortedSet())
            assertEquals("plurals in $lang", en.plurals.keys.toSortedSet(), r.plurals.keys.toSortedSet())
        }
    }

    @Test
    fun samePlaceholdersInEveryLanguage() {
        val en = res.getValue("en")
        for ((lang, r) in res) {
            for ((name, text) in r.strings) {
                val base = en.strings[name] ?: continue
                assertEquals("placeholders of $name in $lang", placeholders(base), placeholders(text))
            }
            for ((name, items) in r.plurals) {
                val base = en.plurals[name]?.get("other") ?: continue
                assertEquals("placeholders of $name (other) in $lang", placeholders(base), placeholders(items["other"].orEmpty()))
            }
        }
    }

    @Test
    fun everyPluralHasItsOtherForm() {
        for ((lang, r) in res) {
            for ((name, items) in r.plurals) {
                val other = items["other"]
                assertTrue("$name in $lang has no \"other\"", other != null)
                // A form may leave the count out ("Every hour"), but has nothing "other" lacks.
                for ((q, text) in items) {
                    assertTrue("$name ($q) in $lang", placeholders(other!!).containsAll(placeholders(text)))
                }
            }
        }
    }
}
