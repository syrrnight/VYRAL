package app.aveu.night

import app.aveu.night.data.model.ShelfItem
import app.aveu.night.data.model.ShelfLayout
import app.aveu.night.data.model.Song
import app.aveu.night.ui.offlineRecommendationShelves
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class OfflineRecommendationsTest {
    @Test
    fun shelvesContainOnlyLocalMediaAndKeepLocalPlaybackUris() {
        val song = Song("audio-id", "Local song", "Artist", null, localUri = "file:///music/song.flac")
        val video = Song("video-id", "Local video", "", null, isVideo = true, localUri = "content://media/video/9")
        val remoteOnly = Song("remote-id", "Remote", "Artist", null)

        val shelves = offlineRecommendationShelves(
            media = listOf(song, video, remoteOnly),
            playlistItems = listOf(ShelfItem("Saved mix", "1 song", null, null, "local:offline:p1")),
            madeForYouTitle = "Offline picks",
            musicTitle = "Local music",
            videosTitle = "Local videos",
            playlistsTitle = "Playlists",
        )

        assertEquals(listOf("Offline picks", "Local music", "Local videos", "Playlists"), shelves.map { it.title })
        assertEquals("file:///music/song.flac", shelves[0].items[0].localUri)
        assertTrue(shelves[2].items.single().isVideo)
        assertEquals(ShelfLayout.VIDEO, shelves[2].layout)
        assertFalse(shelves.flatMap { it.items }.any { it.videoId == remoteOnly.videoId })
        assertNull(shelves[0].items.first().browseId)
    }

    @Test
    fun preferredLocalTracksLeadAndDuplicateFilesAreRemoved() {
        val first = Song("first", "First", "", null, localUri = "file:///first.mp3")
        val second = Song("second", "Second", "", null, localUri = "file:///second.mp3")
        val shelves = offlineRecommendationShelves(
            media = listOf(first, second, first.copy(title = "Duplicate")),
            playlistItems = emptyList(),
            preferredIds = listOf("second"),
            madeForYouTitle = "Offline picks",
            musicTitle = "Local music",
            videosTitle = "Local videos",
            playlistsTitle = "Playlists",
        )

        assertEquals(listOf("second", "first"), shelves.first().items.mapNotNull { it.videoId })
        assertEquals(2, shelves.first().items.size)
    }
}
