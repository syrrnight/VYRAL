package app.aveu.night.data.model

import app.aveu.night.data.innertube.InnertubeParser
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class ExploreShelfFilterTest {
    @Test
    fun indianAndFunkShelvesAreSmallAndShownAfterOtherMusic() {
        val normal = HomeShelf("New releases", listOf(ShelfItem("Track", "Artist", null, "1", null)))
        val indian = HomeShelf(
            "Hindi and Bollywood hits",
            (1..5).map { ShelfItem("Track $it", "Artist", null, "$it", null) },
            moreBrowseId = "more",
            moreParams = "next",
        )
        val funk = HomeShelf("Funk", (1..4).map { ShelfItem("Funk $it", "Artist", null, "f$it", null) })

        val result = listOf(indian, normal, funk).deprioritizeIndianAndFunk()

        assertEquals(listOf("New releases", "Hindi and Bollywood hits", "Funk"), result.map(HomeShelf::title))
        assertEquals(2, result[1].items.size)
        assertEquals(null, result[1].moreBrowseId)
        assertEquals(2, result[2].items.size)
        assertFalse(ShelfItem("Dil Ki Dhadkan", "Indian Artist", null, "song", null).let {
            HomeShelf("Listen again", listOf(it)).isLowPriorityMusic()
        })
    }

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
    fun differentSongsFromTheSameAlbumAreExcludedAcrossShelves() {
        val lead = ShelfItem("Lead single", "Artist", "https://lh3.googleusercontent.com/cover=w120", "lead", null, albumId = "MPRE-album")
        val albumTrack = ShelfItem("Album track", "Artist", null, "track", null, albumId = "MPRE-album")
        val coverMatch = ShelfItem("Another album track", "Artist", "https://lh3.googleusercontent.com/cover=w300", "cover", null)
        val otherAlbum = ShelfItem("Different album", "Artist", null, "other", null, albumId = "MPRE-other")
        val video = lead.copy(videoId = "video", isVideo = true)
        val result = listOf(HomeShelf("Fresh", listOf(lead)), HomeShelf("Popular", listOf(albumTrack, coverMatch, otherAlbum, video)))
            .withoutDuplicateSongs()

        assertEquals(listOf(lead), result[0].items)
        assertEquals(listOf(otherAlbum, video), result[1].items)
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
