package io.github.napolitain.cdb

import io.github.napolitain.cdb.bridge.Setting
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class NamesTest {
    private fun setting(name: String) = Setting(name, "x", true, emptyList(), null)

    @Test
    fun `names and values are written for people`() {
        assertEquals("AF-S priority", Names.of("af-s-priority"))
        assertEquals("ISO auto max", Names.of("iso-auto-max"))
        assertEquals("APS-C", Names.of("aps-c"))
        assertEquals("f/2.8", Names.value("aperture", "2.8"))
        assertEquals("1/250", Names.value("shutter-speed", "1/250"))
        assertEquals("Auto", Names.value("iso", "auto"))
        assertEquals("AF-S", Names.value("focus-mode", "af-s"))
        assertEquals("Flexible spot M", Names.value("focus-area", "flexible-spot-m"))
        assertEquals("cards and phone", Names.value("save-to", "both"))
    }

    @Test
    fun `every setting of the library keeps its own name and place`() {
        val table = File("../../crates/libcdb/src/settings/table.rs").readText()
        val names = Regex("""setting\(\s*"([a-z0-9-]+)"""").findAll(table).map { it.groupValues[1] }.toList()
        assertTrue(names.size > 150)
        val same = names.groupBy { Names.group(it) + Names.of(it) }.filterValues { it.size > 1 }
        assertEquals(emptyMap<String, List<String>>(), same)
        assertEquals(names.size, grouped(names.map(::setting), "").sumOf { it.second.size })
        assertEquals("Focus", Names.group("focus-mode"))
        assertEquals("Shooting", Names.group("focus-bracket-shots"))
        assertEquals("Movie", Names.group("movie-format"))
    }

    @Test
    fun `the most used settings come first`() {
        val settings = listOf("bulb-time", "flash", "iso", "aperture", "mode").map(::setting)
        assertEquals(listOf("mode", "aperture", "iso", "flash", "bulb-time"), grouped(settings, "").single().second.map { it.name })
    }

    @Test
    fun `search finds words in any order`() {
        val settings = listOf("focus-mode", "iso", "iso-auto-max").map(::setting)
        assertEquals(listOf("iso-auto-max"), grouped(settings, " max iso ").flatMap { it.second }.map { it.name })
        assertEquals(emptyList<Any>(), grouped(settings, "zebra"))
    }
}
