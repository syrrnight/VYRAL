package app.aveu.night.data

import app.aveu.night.data.model.castArtworkUrl
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class CastArtworkTest {
    @Test fun receiverGetsTheAlbumCoverAndAStableYouTubeFallback() {
        assertEquals("https://cover.example/album.jpg", castArtworkUrl("https://cover.example/album.jpg", "dQw4w9WgXcQ"))
        assertEquals("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg", castArtworkUrl(null, "dQw4w9WgXcQ"))
        assertEquals("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg", castArtworkUrl("content://album/1", "dQw4w9WgXcQ"))
        assertEquals("https://lh3.googleusercontent.com/cover=w544-h544", castArtworkUrl("https://lh3.googleusercontent.com/cover=w60-h60", "dQw4w9WgXcQ"))
    }
    @Test fun deviceLocalImagesAndMalformedUrlsAreNotSentToTheReceiver() {
        for (image in listOf("file:///private/cover.jpg", "content://cover/1", "https:///broken", "https://name:password@cover.example/a")) {
            assertNull(castArtworkUrl(image, "source:track"))
        }
        assertNull(castArtworkUrl(null, "not a video"))
    }
}
