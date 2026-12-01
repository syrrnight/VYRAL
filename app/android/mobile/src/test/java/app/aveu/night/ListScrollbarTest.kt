package app.aveu.night

import app.aveu.night.ui.components.ScrollbarGeometry
import app.aveu.night.ui.components.scrollbarGeometry
import app.aveu.night.ui.components.scrollbarTarget
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ListScrollbarTest {
    @Test
    fun `thumb follows the beginning middle and end of a long list`() {
        assertEquals(ScrollbarGeometry(0f, 50f), scrollbarGeometry(0f, 10f, 100, 500f, 48f))
        assertEquals(ScrollbarGeometry(225f, 50f), scrollbarGeometry(45f, 10f, 100, 500f, 48f))
        assertEquals(ScrollbarGeometry(450f, 50f), scrollbarGeometry(90f, 10f, 100, 500f, 48f))
    }

    @Test
    fun `large libraries keep a grabbable thumb without shortening the scroll range`() {
        val geometry = scrollbarGeometry(496f, 8f, 1000, 500f, 48f)!!
        assertEquals(48f, geometry.thumbHeight, 0.001f)
        val fraction = geometry.fractionAt(geometry.thumbTop + 17f, 17f, 500f)
        assertEquals(0.5f, fraction, 0.001f)
        assertEquals(496f, scrollbarTarget(fraction, 8f, 1000), 0.001f)
    }

    @Test
    fun `partially visible artwork headers preserve the grab position`() {
        val geometry = scrollbarGeometry(0.75f, 5.25f, 100, 600f, 48f)!!
        val fraction = geometry.fractionAt(geometry.thumbTop + 24f, 24f, 600f)
        assertEquals(0.75f, scrollbarTarget(fraction, 5.25f, 100), 0.001f)
    }

    @Test
    fun `drag and accessibility targets stay inside a changing list`() {
        val geometry = ScrollbarGeometry(100f, 48f)
        assertEquals(0f, geometry.fractionAt(-100f, 24f, 500f), 0f)
        assertEquals(1f, geometry.fractionAt(900f, 24f, 500f), 0f)
        assertEquals(0f, scrollbarTarget(-1f, 10f, 100), 0f)
        assertEquals(90f, scrollbarTarget(2f, 10f, 100), 0f)
        assertEquals(0f, scrollbarTarget(0.5f, 10f, 0), 0f)
        assertEquals(0f, scrollbarTarget(Float.NaN, 10f, 100), 0f)
    }

    @Test
    fun `empty fitting and unmeasured lists have no scrollbar`() {
        assertNull(scrollbarGeometry(0f, 0f, 0, 500f, 48f))
        assertNull(scrollbarGeometry(0f, 5f, 5, 500f, 48f))
        assertNull(scrollbarGeometry(0f, 10f, 100, 0f, 48f))
        assertNull(scrollbarGeometry(Float.NaN, 10f, 100, 500f, 48f))
        assertEquals(0f, ScrollbarGeometry(0f, 10f).fractionAt(5f, 0f, 10f), 0f)
    }
}
