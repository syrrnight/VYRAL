package app.aveu.night.data.model

import app.aveu.night.data.innertube.InnertubeParser
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class ExploreShelfFilterTest {
    @Test
    fun duplicateTracksAreRemovedAcrossShelvesButOtherCardsRemain() {
        val first = ShelfItem("Song", "Artist", null, "same-id", null)
        val duplicate = ShelfItem("Song again", "Artist", null, "same-id", null)
        val unique = ShelfItem("Unique", "Artist", null, "other-id", null)
        val playlist = ShelfItem("Mix", "Playlist", null, null, "PL123")

        val result = listOf(
            HomeShelf("First", listOf(first)),
            HomeShelf("Second", listOf(duplicate, unique, playlist)),
        ).withoutDuplicateSongs()

        assertEquals(listOf(first), result[0].items)
        assertEquals(listOf(unique, playlist), result[1].items)
    }

    @Test
    fun aiMusicDetectionUsesLabelsAndKnownAiArtists() {
        assertTrue(AiMusicFilter.isGenerated("AI-generated song"))
        assertTrue(AiMusicFilter.isGenerated("Synthetic vocals"))
        assertTrue(AiMusicFilter.isGenerated("KI"))
        assertTrue(AiMusicFilter.isGenerated("Wolfskald"))
        assertTrue(AiMusicFilter.isGenerated("wolfskald music"))
        assertTrue(AiMusicFilter.isGenerated("Breaking Rust - Topic"))
        assertTrue(AiMusicFilter.isGenerated("Musik, erstellt mit KI"))
        assertFalse(AiMusicFilter.isGenerated("Dil Ki Dhadkan"))
        assertFalse(AiMusicFilter.isGenerated("Live studio recording"))
    }

    @Test
    fun watchQueueHonorsSwitchAndRecognizesBadgesAndChannelIds() {
        val queue = Json.parseToJsonElement("""
            [
              {"playlistPanelVideoRenderer":{"videoId":"regular","title":{"runs":[{"text":"Dil Ki Dhadkan"}]}}},
              {"playlistPanelVideoRenderer":{"videoId":"badge","title":{"runs":[{"text":"Hidden badge"}]},
                "badges":[{"metadataBadgeRenderer":{"accessibilityData":{"accessibilityData":{"label":"KI"}}}}]}},
              {"playlistPanelVideoRenderer":{"videoId":"channel","title":{"runs":[{"text":"Unlabeled upload"}]},
                "longBylineText":{"runs":[{"text":"Alternate credit","navigationEndpoint":{"browseEndpoint":{"browseId":"UC5cNPPZkIlZOF60h0iPwMqg"}}}]}}}
            ]
        """.trimIndent())
        val previous = AiMusicFilter.hideGenerated.value
        try {
            AiMusicFilter.hideGenerated.value = true
            assertEquals(listOf("regular"), InnertubeParser.parseWatchQueue(queue).map { it.videoId })
            assertEquals(listOf("regular", "badge", "channel"), InnertubeParser.parseWatchQueue(queue, filterAiMusic = false).map { it.videoId })
            AiMusicFilter.hideGenerated.value = false
            assertEquals(listOf("regular", "badge", "channel"), InnertubeParser.parseWatchQueue(queue).map { it.videoId })
        } finally {
            AiMusicFilter.hideGenerated.value = previous
        }
    }
}
