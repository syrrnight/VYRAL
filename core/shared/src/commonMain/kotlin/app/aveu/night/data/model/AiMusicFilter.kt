package app.aveu.night.data.model

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

object AiMusicFilter {
    val hideGenerated = MutableStateFlow(true)

    private val knownChannels = setOf(
        "UC5cNPPZkIlZOF60h0iPwMqg", "UCyw8IPzAknicD_nrfZ1mvNA", // Wolfskald
        "UCTH2Iy0erLYQSPRILNaG2sg", // Breaking Rust
        "UCZG4h_e-DvW_5tAAZB9GqEA", // The Velvet Sundown
    )
    private val knownArtists = setOf("wolfskald", "wolfskald music", "breaking rust", "the velvet sundown", "xania monet")
    private val markers = Regex(
        """\b(?:ki[ -]+(?:musik|generiert|erzeugt)|ai[ -]+(?:generated|music|cover|vocals)|(?:generated|made|created)[ -]+(?:by|with)[ -]+(?:ai|artificial intelligence)|(?:generiert|erstellt)[ -]+mit[ -]+ki|synthetic[ -]+(?:music|vocals)|música generada (?:por|con) ia|musique générée par (?:l['’])?ia)\b""",
        RegexOption.IGNORE_CASE,
    )
    private val musicMarkers = listOf("música gerada por ia", "موسیقی تولید شده با هوش مصنوعی", "آهنگ ساخته شده با هوش مصنوعی")
    private val disclosureTags = setOf("ai", "ki", "ia", "made with ai", "altered or synthetic content")
    private val unrelatedFields = setOf("contents", "items", "recommendations", "menu", "trackingParams", "clickTrackingParams", "url")
    private val disclosureFields = setOf("label", "tooltip", "disclosure")

    fun isGenerated(vararg values: String?): Boolean =
        values.any { it != null && matchesText(it) }

    fun shouldHide(renderer: JsonElement, vararg credits: String?): Boolean =
        hideGenerated.value && (isGenerated(*credits) || hasDisclosure(renderer))

    fun shouldHide(song: Song): Boolean = hideGenerated.value && (
        isGenerated(song.title, song.artist, song.artistId) ||
            song.artists.any { isGenerated(it.name, it.browseId) }
        )

    private fun matchesText(value: String): Boolean {
        val normalized = value.trim().lowercase()
        return value in knownChannels || normalized == "ki" ||
            normalized.removeSuffix(" - topic") in knownArtists ||
            markers.containsMatchIn(value) || musicMarkers.any(normalized::contains)
    }

    private fun hasDisclosure(value: JsonElement, badge: Boolean = false): Boolean = when (value) {
        is JsonArray -> value.any { hasDisclosure(it, badge) }
        is JsonObject -> value.any { (key, child) ->
            val childIsBadge = badge || key.contains("badge", ignoreCase = true) ||
                key in disclosureFields
            key !in unrelatedFields && hasDisclosure(child, childIsBadge)
        }
        is JsonPrimitive -> value.isString && value.contentOrNull?.let { text ->
            matchesText(text) || badge && text.trim().lowercase() in disclosureTags
        } == true
    }
}
