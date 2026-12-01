package app.aveu.night.data

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.async
import kotlinx.coroutines.CoroutineStart
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertFailsWith

class PlaybackSourceSelectionTest {
    @Test fun youtubeStartsEvenWhenTheUpgradeIsAlreadyReady() = runBlocking {
        val chosen = youtubeFirst(CompletableDeferred(Result.success("YouTube")), CompletableDeferred("FLAC"))
        assertEquals(PlaybackSourceSelection.YouTube("YouTube"), chosen)
    }

    @Test fun refusedYouTubeFallsBackToTheAvailableSource() = runBlocking {
        val chosen = youtubeFirst(CompletableDeferred(Result.failure<String>(IllegalStateException("refused"))), CompletableDeferred("FLAC"))
        assertEquals(PlaybackSourceSelection.Source("FLAC"), chosen)
    }

    @Test fun aSlowYouTubeDoesNotBlockPlaybackOrCancelTheUpgradeLookup() = runBlocking {
        val youtube = CompletableDeferred<Result<String>>()
        val source = CompletableDeferred<String?>("FLAC")
        assertEquals(PlaybackSourceSelection.Source("FLAC"), youtubeFirst(youtube, source, youtubeWaitMs = 1))
        assertFalse(youtube.isCancelled)
    }

    @Test fun aPrimaryStartLeavesTheUpgradeLookupRunning() = runBlocking {
        val source = CompletableDeferred<String?>()
        assertEquals(PlaybackSourceSelection.YouTube("YouTube"), youtubeFirst(CompletableDeferred(Result.success("YouTube")), source))
        assertFalse(source.isCancelled)
    }

    @Test fun sourceLookupStaysOffTheYouTubeStartupPath() = runBlocking {
        val source = async(start = CoroutineStart.LAZY) { "FLAC" }
        try {
            assertEquals(PlaybackSourceSelection.YouTube("YouTube"), youtubeFirst(CompletableDeferred(Result.success("YouTube")), source))
            assertFalse(source.isActive)
            assertFalse(source.isCancelled)
        } finally { source.cancel() }
    }

    @Test fun noPlayableProviderKeepsTheOriginalFailure() {
        assertFailsWith<IllegalStateException> { runBlocking {
            youtubeFirst(CompletableDeferred(Result.failure<String>(IllegalStateException("refused"))), CompletableDeferred<String?>().apply { complete(null) })
        } }
    }
}
