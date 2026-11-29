package app.aveu.night.data.settings

import app.aveu.night.data.model.HomeShelf
import app.aveu.night.data.model.LibraryPage
import app.aveu.night.data.model.ShelfItem
import app.aveu.night.data.model.Song
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LocalOnlyLibraryTest {
    @Test
    fun queuedLikesBecomePlayableLibrarySongsAndACollectionCard() {
        val song = PendingLibraryChange(
            LibraryChangeKind.LIKE, "video", "LIKE", "video", null,
            title = "Quiet Light", subtitle = "The National", thumbnailUrl = "cover.jpg",
        )

        val library = applyPendingLibraryChanges(LibraryPage(emptyList(), emptyList(), emptyList()), listOf(song))

        assertEquals("Quiet Light", library.likedSongs.single().title)
        assertEquals("The National", library.likedSongs.single().artist)
        assertEquals(LOCAL_ONLY_LIKED_BROWSE_ID, library.shelves.single().items.single().browseId)
    }

    @Test
    fun queuedArtistAndPlaylistSavesAppearAndCanBeRemoved() {
        val artist = ShelfItem("Artist", "", "artist.jpg", null, "UCartist")
        val playlist = ShelfItem("Mix", "", "mix.jpg", null, "VLmix")
        val base = LibraryPage(
            likedSongs = emptyList(),
            librarySongs = emptyList(),
            shelves = listOf(HomeShelf("Artists", listOf(artist)), HomeShelf("Playlists", listOf(playlist))),
        )
        val changes = listOf(
            PendingLibraryChange(LibraryChangeKind.ARTIST, "UCartist", "false", "UCartist", null, collection = "Artists"),
            PendingLibraryChange(
                LibraryChangeKind.ARTIST, "UCnew", "true", "UCnew", null,
                title = "New Artist", thumbnailUrl = "new.jpg", collection = "Artists",
            ),
            PendingLibraryChange(LibraryChangeKind.RELEASE, "VLmix", "false", "VLmix", null, collection = "Playlists"),
            PendingLibraryChange(
                LibraryChangeKind.RELEASE, "VLnew", "true", "VLnew", null,
                title = "New Playlist", collection = "Playlists",
            ),
        )

        val result = applyPendingLibraryChanges(base, changes)

        assertNull(result.shelves.first { it.title == "Artists" }.items.firstOrNull { it.browseId == "UCartist" })
        assertEquals("New Artist", result.shelves.first { it.title == "Artists" }.items.single().title)
        assertNull(result.shelves.first { it.title == "Playlists" }.items.firstOrNull { it.browseId == "VLmix" })
        assertEquals("New Playlist", result.shelves.first { it.title == "Playlists" }.items.last().title)
    }

    @Test
    fun queuedUnlikesRemoveSongsFromTheLocalLibrary() {
        val base = LibraryPage(listOf(Song("video", "Song", "Artist", null)), emptyList(), emptyList())
        val unlike = PendingLibraryChange(LibraryChangeKind.LIKE, "video", "INDIFFERENT", "video", null)

        assertTrue(applyPendingLibraryChanges(base, listOf(unlike)).likedSongs.isEmpty())
    }
}
