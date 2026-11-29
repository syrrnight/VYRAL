package app.aveu.night.data.spotify

import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class SpotifyTrackMatcherTest {
    @Test
    fun matchesTheSameTrackAcrossACommonVideoSuffix() {
        assertNotNull(
            SpotifyTrackMatcher.score(
                sourceTitle = "Midnight City (Official Video)",
                sourceArtist = "M83",
                sourceDurationMs = 244_000,
                candidateTitle = "Midnight City",
                candidateArtists = listOf("M83"),
                candidateDurationMs = 243_000,
            ),
        )
    }

    @Test
    fun rejectsATrackWithAnUnrelatedArtist() {
        assertNull(
            SpotifyTrackMatcher.score(
                sourceTitle = "Midnight City",
                sourceArtist = "M83",
                sourceDurationMs = 244_000,
                candidateTitle = "Midnight City",
                candidateArtists = listOf("Another Artist"),
                candidateDurationMs = 243_000,
            ),
        )
    }

    @Test
    fun rejectsAnOtherwiseSimilarTrackWithAnImplausibleDuration() {
        assertNull(
            SpotifyTrackMatcher.score(
                sourceTitle = "Midnight City",
                sourceArtist = "M83",
                sourceDurationMs = 244_000,
                candidateTitle = "Midnight City",
                candidateArtists = listOf("M83"),
                candidateDurationMs = 100_000,
            ),
        )
    }
}
