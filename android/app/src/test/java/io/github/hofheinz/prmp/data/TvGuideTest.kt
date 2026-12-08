package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.Channel
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.kxml2.io.KXmlParser
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.util.zip.GZIPOutputStream

class TvGuideTest {
    private val xml = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE tv SYSTEM "xmltv.dtd">
<tv generator-info-name="test">
  <channel id="srf1"><display-name>SRF 1</display-name><icon src="x.png"/></channel>
  <channel id="zdf"><display-name lang="de">ZDF</display-name></channel>
  <channel id="other"><display-name>Elsewhere TV</display-name></channel>
  <programme start="20261208190000 +0100" stop="20261208193000 +0100" channel="srf1">
    <title lang="de">Tagesschau</title><desc lang="de">Nachrichten &amp; Wetter</desc>
    <category>News</category><episode-num system="xmltv_ns">1.4.</episode-num><date>2026</date>
  </programme>
  <programme start="20261208193000 +0100" channel="srf1"><title>Meteo</title></programme>
  <programme start="20261208200000 +0100" stop="20261208213000 +0100" channel="srf1">
    <title>Film</title><sub-title>Teil 1</sub-title><credits><actor>A</actor></credits>
  </programme>
  <programme start="20261230200000 +0100" stop="20261230213000 +0100" channel="srf1"><title>Too late</title></programme>
  <programme start="20261208200000 +0100" stop="20261208210000 +0100" channel="zdf"><title>heute</title></programme>
  <programme start="20261208200000 +0100" stop="20261208210000 +0100" channel="other"><title>Nobody</title></programme>
</tv>"""

    private val channels = listOf(
        Channel(id = 1, name = "SRF 1 HD"),
        Channel(id = 2, name = "Zweites", epgId = "ZDF"),
        Channel(id = 3, name = "SRF 1"),
        Channel(id = 4, name = "Unmatched"),
    )

    @Test fun times() {
        assertEquals(1_796_752_800L, XmlTv.time("20261208190000 +0100"))
        assertEquals(1_796_756_400L, XmlTv.time("20261208190000"))
        assertEquals(1_796_756_400L, XmlTv.time("20261208200000 +01:00"))
        assertEquals(0L, XmlTv.time("19700101000000 +0000"))
        assertNull(XmlTv.time("2026"))
        assertEquals("S2 E5", XmlTv.episodeNum("xmltv_ns", "1.4."))
        assertEquals("E3", XmlTv.episodeNum("xmltv_ns", ".2/10."))
        assertEquals("S01E05", XmlTv.episodeNum("onscreen", "S01E05"))
    }

    @Test fun names() {
        assertEquals("srf1", GuideMatcher.key("SRF 1 HD"))
        assertEquals("srf1", GuideMatcher.key("srf1"))
        assertEquals("prosieben", GuideMatcher.key("ProSieben.ch@SD"))
        assertEquals("hd", GuideMatcher.key("HD"))
    }

    @Test fun readAndUpload() {
        val gz = ByteArrayOutputStream().also { o -> GZIPOutputStream(o).use { it.write(xml.toByteArray()) } }.toByteArray()
        for (bytes in listOf(xml.toByteArray(), gz)) {
            val p = KXmlParser()
            p.setInput(unpack(ByteArrayInputStream(bytes)), null)
            val from = XmlTv.time("20261208180000 +0100")!!
            val r = XmlTv.read(p, GuideMatcher(channels), from, from + 7 * 86400)
            assertEquals(3, r.guideChannels)
            assertEquals(setOf(1L, 2L, 3L), r.programmes.keys)
            val srf = r.programmes.getValue(1)
            assertEquals(listOf("Tagesschau", "Meteo", "Film"), srf.map { it.title })
            assertEquals("Nachrichten & Wetter", srf[0].desc)
            assertEquals("S2 E5", srf[0].episode)
            assertEquals(2026, srf[0].year)
            assertEquals("News", srf[0].category)
            // Without a stop: until the next one.
            assertEquals(srf[2].start, srf[1].stop)
            assertEquals("Teil 1", srf[2].subtitle)
            assertEquals(srf, r.programmes.getValue(3))
            assertEquals(listOf("heute"), r.programmes.getValue(2).map { it.title })

            val up = Json.parseToJsonElement(String(XmlTv.upload("u", r.programmes))).jsonObject
            assertEquals(3, up.getValue("channels").jsonObject.getValue("1").jsonArray.size)
            assertTrue(up.toString().contains("\"source\":\"u\""))
        }
    }
}
