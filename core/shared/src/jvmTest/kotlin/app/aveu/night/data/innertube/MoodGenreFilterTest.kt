package app.aveu.night.data.innertube

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlin.test.Test
import kotlin.test.assertEquals

class MoodGenreFilterTest {
    private fun json(text: String): JsonObject = Json.parseToJsonElement(text).jsonObject

    @Test
    fun hanukkahGenresAreRemovedWithoutHidingOtherSearchCategories() {
        val response = json(
            """
            {"contents":{"singleColumnBrowseResultsRenderer":{"tabs":[{"tabRenderer":{"content":{"sectionListRenderer":{"contents":[
              {"gridRenderer":{"header":{"gridHeaderRenderer":{"title":{"runs":[{"text":"Moods"}]}}},"items":[
                {"musicNavigationButtonRenderer":{"buttonText":{"runs":[{"text":"Hanukkah"}]},"clickCommand":{"browseEndpoint":{"browseId":"holiday"}}}},
                {"musicNavigationButtonRenderer":{"buttonText":{"runs":[{"text":"Focus"}]},"clickCommand":{"browseEndpoint":{"browseId":"focus"}}}}
              ]}},
              {"gridRenderer":{"header":{"gridHeaderRenderer":{"title":{"runs":[{"text":"Chanukah"}]}}},"items":[
                {"musicNavigationButtonRenderer":{"buttonText":{"runs":[{"text":"Chanukah favorites"}]},"clickCommand":{"browseEndpoint":{"browseId":"chanukah"}}}}
              ]}}
            ]}}}}]}}}
            """.trimIndent(),
        )

        val sections = InnertubeParser.parseMoodAndGenres(response)

        assertEquals(listOf("Moods"), sections.map { it.title })
        assertEquals(listOf("Focus"), sections.single().items.map { it.title })
    }
}
