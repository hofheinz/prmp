package io.github.hofheinz.prmp.widget

import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.AtmosphereSpeed
import io.github.hofheinz.prmp.api.LightsInfo
import io.github.hofheinz.prmp.api.RoutineAction
import io.github.hofheinz.prmp.ui.lights.Routines
import io.github.hofheinz.prmp.ui.lights.paletteNameRes
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Test

/** The widget's stored buttons and what they show. */
class WidgetStoreTest {
    private val ser = ListSerializer(WidgetButton.serializer())

    @Test
    fun widgetsBelongToTheFirstPairing() {
        val p = io.github.hofheinz.prmp.data.MemoryPrefs("version" to 2, "w5" to "[]", "w9" to "[]")
        WidgetStore.migrate(p)
        assertEquals(mapOf("version" to WidgetStore.VERSION, "w5" to "[]", "w9" to "[]", "p5" to 1L, "p9" to 1L), p.map)
    }

    @Test
    fun version1ButtonsAreMigrated() {
        val v1 = """[{"kind":"group","id":"3","label":"Living room"},{"kind":"light","id":"0x01","label":"Sofa"}]"""
        val buttons = Json.decodeFromString(ser, WidgetStore.migrateButtons(v1, 1))
        assertEquals(listOf("group", "light"), buttons.map { it.kind })
        assertEquals(3L, buttons[0].group)
        assertEquals(null, buttons[1].group)
        assertEquals("Sofa", buttons[1].label)
        // Already current, or not readable: unchanged.
        val v2 = WidgetStore.migrateButtons(v1, 1)
        assertEquals(v2, WidgetStore.migrateButtons(v2, WidgetStore.VERSION))
        assertEquals("garbage", WidgetStore.migrateButtons("garbage", 1))
    }

    @Test
    fun scenesAndAtmospheresShowTheirState() {
        val info = ApiJson.decodeFromString(
            LightsInfo.serializer(),
            """{"devices":[{"name":"Sofa","ieee":"0x01","kind":"light","state":{"state":"ON"}}],
               "groups":[{"id":3,"name":"Living room","members":["Sofa"],"room":true,
                          "scenes":[{"id":1,"name":"Evening"},{"id":2,"name":"Bright"}],"scene":2,
                          "atmosphere":{"palette":"ocean","speed":0.323,"brightness":150,"depth":0.6,"name":"Ocean","paused":false},
                          "shortcuts":["ocean","fire"],"state":{"on":true}}],
               "palettes":[{"id":"ocean","name":"Ocean","colors":["#0b3d91","#00bcd4"],"speed":0.323,"builtin":true},
                           {"id":"fire","name":"Embers","colors":["#d62200","#ff5a00"],"builtin":true,"renamed":true,"changed":true},
                           {"id":"custom-1","name":"Mine","colors":["#ff0000","#00ff00"]}]}""",
        )
        assertEquals(Lit.ON, info.lit(WidgetButton(WidgetButton.GROUP, "3", "Living room", group = 3)))
        assertEquals(Lit.ON, info.lit(WidgetButton(WidgetButton.GROUP, "3", "Living room")), "version 1 button")
        assertEquals(Lit.OFF, info.lit(WidgetButton.scene(3, 1, "Evening")))
        assertEquals(Lit.ON, info.lit(WidgetButton.scene(3, 2, "Bright")))
        assertEquals(Lit.UNKNOWN, info.lit(WidgetButton.scene(3, 9, "Gone")))
        assertEquals(Lit.OFF, info.lit(WidgetButton.nextScene(3, "Living room")))
        assertEquals(Lit.ON, info.lit(WidgetButton.atmosphere(3, "ocean", "Ocean")))
        assertEquals(Lit.OFF, info.lit(WidgetButton.atmosphere(3, "custom-1", "Mine")))
        assertEquals(Lit.UNKNOWN, info.lit(WidgetButton.atmosphere(3, "custom-9", "Gone")))
        assertEquals(Lit.UNKNOWN, info.lit(WidgetButton.atmosphere(4, "ocean", "Ocean")))
        assertEquals("Living room", info.target(WidgetButton.scene(3, 1, "Evening")))
        assertEquals("Sofa", info.target(WidgetButton(WidgetButton.LIGHT, "0x01", "Sofa")))
        assertEquals(true, info.palettes[0].builtin)
        assertEquals(0.6f, info.group(3)!!.atmosphere!!.depth)
        // Speed 0.323: a change every 20 s; the ends of the scale.
        assertEquals(20.0, AtmosphereSpeed.period(info.palettes[0].speed), 0.1)
        assertEquals(60.0, AtmosphereSpeed.period(0f), 1e-9)
        assertEquals(2.0, AtmosphereSpeed.period(1f), 1e-9)
        assertEquals(10.0, AtmosphereSpeed.period(AtmosphereSpeed.MEDIUM), 0.1)
        assertEquals(listOf("ocean", "fire"), info.group(3)!!.shortcuts)
        // Built-in palettes are named in the app's language until renamed.
        assertEquals(R.string.palette_ocean, paletteNameRes(info.palette("ocean")!!))
        assertEquals(null, paletteNameRes(info.palette("fire")!!))
        assertEquals(null, paletteNameRes(info.palette("custom-1")!!))
    }

    @Test
    fun routinesShowTheirState() {
        // As the player sends them (0.8.13).
        val info = ApiJson.decodeFromString(
            LightsInfo.serializer(),
            """{"groups":[{"id":3,"name":"Bedroom","members":[],"room":true,"scenes":[{"id":1,"name":"Evening"}]},
                          {"id":4,"name":"Hall","members":[],"room":true}],
               "routines":[{"id":1,"name":"Morning","enabled":true,"rooms":[3],
                            "action":{"kind":"wake_up","minutes":20,"brightness":254,"color_temp":250,"start_brightness":1},
                            "time":"06:45","days":[1,2,3,4,5],"only_if_off":true,"off_after":60,
                            "next":{"at":1766209500,"start":1766208300},"skipped":true,"after":{"at":1766295900,"start":1766294700},
                            "running":{"start_ms":1766208300000,"end_ms":1766209500000,"off_ms":null,"try":false,"progress":0.4}},
                           {"id":2,"name":"Night","enabled":true,"rooms":[4],"action":{"kind":"off"},"only_if_off":false}],
               "clock":{"synced":false,"now":1766208780}}""",
        )
        val morning = info.routineById(1)!!
        assertEquals(RoutineAction.WAKE_UP, morning.action.kind)
        assertEquals(true, morning.fades)
        assertEquals(1766295900L, morning.after?.at)
        assertEquals(0.4, morning.running?.progress)
        assertEquals(null, morning.running?.offMs)
        assertEquals(false, info.clock?.synced)
        assertEquals(morning, info.runningIn(3))
        assertEquals(null, info.runningIn(4))
        assertEquals(RoutineAction.OFF, info.routineById(2)!!.action.kind, "a kind without fields")
        assertEquals(null, info.routineById(2)!!.time, "only by hand")
        assertEquals(Lit.ON, info.lit(WidgetButton.routine(1, "Morning")))
        assertEquals(Lit.OFF, info.lit(WidgetButton.routine(2, "Night")))
        assertEquals(Lit.UNKNOWN, info.lit(WidgetButton.routine(9, "Gone")))
        assertEquals("Night", info.target(WidgetButton.routine(2, "Old name")))
        // What the editor lets through.
        assertEquals(null, Routines.problem(morning, info))
        assertEquals(R.string.routine_need_room, Routines.problem(morning.copy(rooms = emptyList()), info))
        assertEquals(R.string.routine_need_days, Routines.problem(morning.copy(days = emptyList()), info))
        assertEquals(null, Routines.problem(morning.copy(days = emptyList(), date = "2026-12-24"), info), "once")
        assertEquals(null, Routines.problem(morning.copy(days = emptyList(), time = null), info), "by hand")
        val scene = morning.copy(action = RoutineAction(RoutineAction.SCENE, scene = 1))
        assertEquals(null, Routines.problem(scene, info))
        assertEquals(R.string.routine_need_scene, Routines.problem(scene.copy(rooms = listOf(3, 4)), info))
        assertEquals(R.string.routine_need_scene, Routines.problem(scene.copy(action = RoutineAction(RoutineAction.SCENE, scene = 7)), info))
        assertEquals(R.string.routine_need_palette, Routines.problem(morning.copy(action = RoutineAction(RoutineAction.ATMOSPHERE, palette = "gone")), info))
        assertEquals(4000, Routines.kelvin(250))
        assertEquals(2000, Routines.kelvin(Routines.MIRED_WARM))
        val t = Routines.template(RoutineAction.WAKE_UP, "Wake-up light", info)
        assertEquals(listOf(1, 2, 3, 4, 5), t.days)
        assertEquals(emptyList<Long>(), t.rooms, "two rooms: none chosen")
        assertEquals(true, t.onlyIfOff)
    }

    private fun assertEquals(expected: Any?, actual: Any?, message: String) = org.junit.Assert.assertEquals(message, expected, actual)
}
