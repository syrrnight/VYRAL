package app.aveu.night.playback.smart

import org.junit.Assert.assertEquals
import org.junit.Test

class AutomixModelsTest {

    @Test
    fun `default sources point to separate aveu GitHub model files`() {
        val base = "https://github.com/syrrnight/aveu/releases/download/AIModels/model_"
        assertEquals(base + AutomixModels.BEAT.fileName, AutomixModels.defaultSourceUrl(AutomixModels.BEAT))
        assertEquals(base + AutomixModels.VOCALS.fileName, AutomixModels.defaultSourceUrl(AutomixModels.VOCALS))
    }
}
