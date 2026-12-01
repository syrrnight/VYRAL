package app.aveu.night.data

import app.aveu.night.data.model.VersionTimeMap
import java.io.File
import kotlinx.serialization.json.*
import kotlin.test.Test
import kotlin.test.assertEquals

class VersionTimelineParityTest {
    @Test fun androidAndDesktopUseTheSameVersionTimeline() {
        val fixture = generateSequence(File(System.getProperty("user.dir"))) { it.parentFile }
            .map { File(it, "core/parity/version-timeline.json") }.first(File::isFile)
        val data = Json.parseToJsonElement(fixture.readText()).jsonObject
        val timeline = VersionTimeMap(data.getValue("segments").jsonArray.map {
            val s = it.jsonObject
            VersionTimeMap.Segment(s.getValue("fromStartMs").jsonPrimitive.long, s.getValue("toStartMs").jsonPrimitive.long, s.getValue("durationMs").jsonPrimitive.long)
        })
        for ((key, map) in listOf("forward" to timeline, "reverse" to timeline.inverted())) {
            for (case in data.getValue(key).jsonArray) {
                val c = case.jsonArray
                assertEquals(c[1].jsonPrimitive.long, map.map(c[0].jsonPrimitive.long), "$key: $case")
            }
        }
    }
}
