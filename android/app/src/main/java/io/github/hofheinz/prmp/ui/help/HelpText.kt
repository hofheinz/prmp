package io.github.hofheinz.prmp.ui.help

/**
 * The help texts: small Markdown files in `assets/help/<language>/<topic>.md`.
 * Supported: `# title` (first line), `## heading`, `- bullet`, paragraphs
 * separated by blank lines, `**bold**` and links `[text](topic)` to other
 * topics (or `https://…` pages).
 */
object HelpText {
    sealed interface Span {
        data class Text(val text: String) : Span
        data class Bold(val text: String) : Span
        data class Link(val text: String, val target: String) : Span
    }

    sealed interface Block {
        data class Heading(val text: String) : Block
        data class Para(val spans: List<Span>) : Block
        data class Bullet(val spans: List<Span>) : Block
    }

    data class Doc(val title: String, val blocks: List<Block>) {
        /** Topics this one links to. */
        val links: List<String>
            get() = blocks.flatMap { b ->
                when (b) {
                    is Block.Para -> b.spans
                    is Block.Bullet -> b.spans
                    is Block.Heading -> emptyList()
                }
            }.filterIsInstance<Span.Link>().map { it.target }
    }

    private val inline = Regex("""\*\*(.+?)\*\*|\[([^\]]+)]\(([^)\s]+)\)""")

    fun spans(text: String): List<Span> {
        val out = mutableListOf<Span>()
        var at = 0
        for (m in inline.findAll(text)) {
            if (m.range.first > at) out += Span.Text(text.substring(at, m.range.first))
            out += if (m.groupValues[1].isNotEmpty()) Span.Bold(m.groupValues[1]) else Span.Link(m.groupValues[2], m.groupValues[3])
            at = m.range.last + 1
        }
        if (at < text.length) out += Span.Text(text.substring(at))
        return out
    }

    fun parse(text: String): Doc {
        val lines = text.replace("\r", "").lines()
        val title = lines.firstOrNull { it.startsWith("# ") }?.removePrefix("# ")?.trim().orEmpty()
        val blocks = mutableListOf<Block>()
        val para = StringBuilder()
        var bullet: StringBuilder? = null
        fun flush() {
            if (para.isNotBlank()) blocks += Block.Para(spans(para.toString().trim()))
            para.clear()
            bullet?.let { blocks += Block.Bullet(spans(it.toString().trim())) }
            bullet = null
        }
        for (l in lines) {
            when {
                l.startsWith("# ") -> flush()
                l.startsWith("## ") -> { flush(); blocks += Block.Heading(l.removePrefix("## ").trim()) }
                l.startsWith("- ") -> { flush(); bullet = StringBuilder(l.removePrefix("- ")) }
                l.isBlank() -> flush()
                bullet != null -> bullet!!.append(' ').append(l.trim())
                else -> para.append(' ').append(l.trim())
            }
        }
        flush()
        return Doc(title, blocks)
    }
}
