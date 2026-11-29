package app.aveu.night.data.listentogether

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/**
 * What counts as an invite. Anything that is not the aveu URL shape must be refused outright
 * rather than half-parsed: a join is an action taken on someone else's behalf.
 */
class JamInviteTest {

    @Test
    fun `it reads the code out of a aveu invite`() {
        assertEquals("ABC123", JamInvite.parse("aveu://party/ABC123"))
        assertEquals("ABC123", JamInvite.parse("aveu://party/ABC123"))
    }

    @Test
    fun `a code is normalised to upper case`() {
        assertEquals("ABC123", JamInvite.parse("aveu://party/abc123"))
    }

    @Test
    fun `the scheme and host may be in any case`() {
        assertEquals("ABC123", JamInvite.parse("aveu://PARTY/ABC123"))
        assertEquals("ABC123", JamInvite.parse("aveu://Party/abc123"))
    }

    @Test
    fun `query and fragment are ignored`() {
        assertEquals("ABC123", JamInvite.parse("aveu://party/ABC123?server=https%3A%2F%2Fparty.example.com"))
        assertEquals("ABC123", JamInvite.parse("aveu://party/ABC123#top"))
    }

    @Test
    fun `another host is not an invite even with the same path`() {
        assertNull(JamInvite.parse("https://example.com/invite/ABC123"))
    }

    @Test
    fun `plain http is refused`() {
        assertNull(JamInvite.parse("aveu://other/ABC123"))
    }

    @Test
    fun `a wrong-length code is refused`() {
        assertNull(JamInvite.parse("aveu://party/ABC12"))
        assertNull(JamInvite.parse("aveu://party/ABC1234"))
    }

    @Test
    fun `rubbish is refused rather than guessed at`() {
        assertNull(JamInvite.parse(null))
        assertNull(JamInvite.parse(""))
        assertNull(JamInvite.parse("ABC123"))
    }

    @Test
    fun `a built url round-trips`() {
        assertEquals("aveu://party/ZZ99QQ", JamInvite.url("zz99qq"))
        assertEquals("ZZ99QQ", JamInvite.parse(JamInvite.url("zz99qq")))
    }
}
