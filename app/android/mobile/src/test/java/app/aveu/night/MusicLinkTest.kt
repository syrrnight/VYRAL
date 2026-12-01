package app.aveu.night

import app.aveu.night.playback.LinkRequest
import app.aveu.night.playback.MusicLink
import org.junit.Assert.assertEquals
import org.junit.Test

class MusicLinkTest {
    @Test
    fun replayLinksOpenTheReplayPageFromAppAndShareUrls() {
        assertEquals(LinkRequest.Replay, MusicLink.parseAveuLink("replay", emptyList()))
        assertEquals(LinkRequest.Replay, MusicLink.parseAveuSharePath(listOf("replay")))
    }

    @Test
    fun replayPathsDoNotAcceptExtraSegments() {
        assertEquals(null, MusicLink.parseAveuLink("replay", listOf("extra")))
        assertEquals(null, MusicLink.parseAveuSharePath(listOf("replay", "extra")))
    }
}
