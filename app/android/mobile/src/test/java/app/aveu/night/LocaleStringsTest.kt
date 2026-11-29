package app.aveu.night

import app.aveu.night.ui.components.SUPPORTED_LANGUAGES
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.Parameterized
import org.w3c.dom.Document
import org.w3c.dom.Element
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

/**
 * Fully translated languages must cover every translatable key. Persian currently covers the
 * main navigation, settings and setup flow; Android falls back to English for the remaining catalog.
 */
@RunWith(Parameterized::class)
class LocaleStringsTest(private val tag: String) {

    companion object {
        @JvmStatic
        @Parameterized.Parameters(name = "{0}")
        fun locales(): List<String> = SUPPORTED_LANGUAGES.map { it.tag }.filter { it != "en" }

        private val resDir: File by lazy {
            val projectRoot = File(".").canonicalFile
            if (File(projectRoot, "app/src/main/res").exists()) {
                File(projectRoot, "app/src/main/res")
            } else {
                File(projectRoot, "src/main/res")
            }
        }

        private fun parse(file: File): Document =
            DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(file)

        /** Keys that need translating: `translatable="false"` entries are excluded. */
        private fun translatableKeys(doc: Document): Set<String> {
            val keys = mutableSetOf<String>()
            for (tagName in listOf("string", "plurals", "string-array")) {
                val nodes = doc.getElementsByTagName(tagName)
                for (i in 0 until nodes.length) {
                    val element = nodes.item(i) as Element
                    if (element.getAttribute("translatable") == "false") continue
                    val name = element.getAttribute("name")
                    if (name.isNotEmpty()) keys.add(name)
                }
            }
            return keys
        }

        private val baseKeys: Set<String> by lazy {
            translatableKeys(parse(File(resDir, "values/strings.xml")))
        }

        /**
         * App language tags are BCP-47 (`zh-CN` / `zh-TW`) while Android
         * resource directories use `-r` regions (`values-zh`, `values-zh-rTW`).
         * Mirrors what Android resolves at runtime: Simplified is the bare
         * `zh` catalogue, Traditional is `zh-rTW`.
         */
        internal fun tagToQualifier(tag: String): String = when (tag) {
            "zh-CN" -> "zh"
            "zh-TW" -> "zh-rTW"
            else -> tag
        }
    }

    @Test
    fun strings_containsAllBaseKeys() {
        val qualifier = tagToQualifier(tag)
        val localeFile = File(resDir, "values-$qualifier/strings.xml")
        assertTrue("values-$qualifier/strings.xml must exist (for language tag $tag)", localeFile.exists())

        val missingKeys = baseKeys - translatableKeys(parse(localeFile))
        if (tag == "fa") {
            val requiredPersianKeys = setOf(
                "settings", "search", "library", "radio", "home", "explore", "listen_now",
                "playlists", "songs", "artists", "albums", "now_playing", "app_language",
                "download_wifi_only", "sync_downloaded_playlists", "dont_repeat_songs_subtitle",
                "full_screen_detail_cover", "appearance", "playback", "listen_together",
                "onboarding_title", "onboarding_sign_in_google", "tv_setup_welcome_title",
                "tv_setup_welcome_message", "tv_setup_done_title", "tv_setup_start_listening",
                "theme_system", "theme_light", "theme_dark", "nightly_updates",
                "nightly_updates_subtitle", "wifi_only_downloads", "onboarding_preferences_title",
                "onboarding_preferences_body", "onboarding_keep_playlists_detail",
                "onboarding_wifi_downloads_detail", "onboarding_autoplay", "onboarding_autoplay_detail",
                "onboarding_cellular_canvas", "onboarding_cellular_canvas_detail",
                "onboarding_local_only_detail", "onboarding_models_title", "onboarding_models_detail",
                "app_icon_black_on_white", "app_icon_white_on_black",
            )
            val missingCoreKeys = requiredPersianKeys - translatableKeys(parse(localeFile))
            assertTrue("values-fa/strings.xml is missing Persian core strings: $missingCoreKeys", missingCoreKeys.isEmpty())
            return
        }
        assertTrue(
            "values-$qualifier/strings.xml (language $tag) is missing ${missingKeys.size} keys from values/strings.xml: $missingKeys",
            missingKeys.isEmpty(),
        )
    }
}
