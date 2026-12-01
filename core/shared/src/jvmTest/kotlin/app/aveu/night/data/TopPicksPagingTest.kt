package app.aveu.night.data

import app.aveu.night.data.model.Song
import app.aveu.night.data.model.TopPickKind
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class TopPicksPagingTest {
    @Test fun laterBatchesContainNewPlayableSongs() {
        val pool = (1..120).map { Song(videoId = "song-$it", title = "Song $it", artist = "Artist", thumbnailUrl = null) }
        val first = TopPicks.recommendations(pool + pool, emptySet())
        val seen = first.mapNotNull { it.watch?.videoId }.toSet()
        val second = TopPicks.recommendations(pool + pool, seen)
        assertEquals(24, first.size)
        assertEquals(24, second.size)
        assertTrue(second.all { it.watch?.videoId !in seen })
        assertEquals(24, second.map { it.watch?.videoId }.toSet().size)
        assertTrue((first + second).all { it.kind == TopPickKind.RECOMMENDATION && it.watch?.playlistId == "RDAMVM${it.watch?.videoId}" })
    }
}
