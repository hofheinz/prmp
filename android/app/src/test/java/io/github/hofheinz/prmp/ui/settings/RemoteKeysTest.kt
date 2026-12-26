package io.github.hofheinz.prmp.ui.settings

import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.KeyChoice
import io.github.hofheinz.prmp.api.LearntKey
import io.github.hofheinz.prmp.api.RemoteKeys
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The keys of remote controls: what the player says, and what is offered. */
class RemoteKeysTest {
    private val keys = ApiJson.decodeFromString(
        RemoteKeys.serializer(),
        """{
            "assigned": [
              {"key":"red_long","of":"red","long":true,"key_text":"Red key, held","of_text":"Red key","action":"channel:Probe Eins","text":"Channel Probe Eins","by":"config"}
            ],
            "keys": [{"name":"red","text":"Red key"}],
            "groups": [{"name":"tv","text":"Live TV and radio"}],
            "actions": [
              {"name":"channel","group":"tv","text":"Go to a channel","with":"Channel {}","value":{"kind":"name","of":"channel","needed":true},"repeats":false,"available":false},
              {"name":"live_tv","group":"tv","text":"Live TV","with":null,"value":null,"repeats":false,"available":true},
              {"name":"record","group":"tv","text":"Record","value":null,"available":false},
              {"name":"usual","group":"tv","text":"As usual","value":null,"available":true},
              {"name":"seek_back","group":"playback","text":"Jump back","value":{"kind":"number","usual":10,"min":1,"max":3600,"unit":"s","needed":false}}
            ],
            "choices": {"channel":[{"value":"Probe Eins","text":"1  Probe Eins"}]},
            "number_wait": 2.5, "number_wait_range": [0.5, 10], "long_press": 0.6, "long_press_range": [0.3, 3],
            "tv": true, "remotes": ["Test remote"]
        }""",
    )

    @Test
    fun whatThePlayerSays() {
        val a = keys.of("red_long")!!
        assertEquals(listOf("red", "Red key", "config"), listOf(a.of, a.ofText, a.by))
        assertNull(keys.of("red"))
        assertEquals(2.5, keys.numberWait, 0.0)
        assertEquals(listOf(10L, 3600L), keys.actions.last().value!!.let { listOf(it.usual, it.max) })
        assertEquals("1  Probe Eins", keys.choices.getValue("channel").single().text)
        // None came.
        assertNull(ApiJson.decodeFromString(LearntKey.serializer(), """{"key":null}""").key)
    }

    @Test
    fun actionsWithTheirValues() {
        assertEquals("channel" to "3sat: HD", actionName("channel:3sat: HD") to actionValue("channel:3sat: HD"))
        assertEquals("zoom" to null, actionName("zoom") to actionValue("zoom"))
        assertEquals(listOf(30L, null, null, null), listOf(" 30 ", "0", "4000", "x").map { numberIn(it, 1, 3600) })
    }

    @Test
    fun onlyWhatThePlayerHasIsOffered() {
        assertEquals(listOf("live_tv"), shownActions(keys, "tv", null).map { it.name })
        // What is chosen already stays in the list.
        assertEquals(listOf("channel", "live_tv"), shownActions(keys, "tv", "channel:Probe Eins").map { it.name })
        assertTrue(shownActions(keys, "lights", null).isEmpty())
    }

    @Test
    fun longListsAreSearched() {
        val all = listOf(KeyChoice("a", "1  Probe Eins"), KeyChoice("b", "12  Beispiel Kultur"))
        assertEquals(all, found(all, " "))
        assertEquals(listOf("b"), found(all, "kultur beisp").map { it.value })
        assertEquals(listOf("b"), found(all, "12").map { it.value })
        assertTrue(found(all, "zwei").isEmpty())
    }
}
