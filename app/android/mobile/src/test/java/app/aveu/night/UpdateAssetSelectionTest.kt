package app.aveu.night

import app.aveu.night.data.AppUpdateChecker
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class UpdateAssetSelectionTest {

    private val release = Json.parseToJsonElement(
        """
        {"assets":[
          {"name":"aveu-v1.9.1.apk","browser_download_url":"https://x/universal","state":"uploaded","digest":"sha256:${"a".repeat(64)}","size":100},
          {"name":"aveu-v1.9.1_arm64-v8a.apk","browser_download_url":"https://x/arm64","state":"uploaded","digest":"sha256:${"b".repeat(64)}","size":70},
          {"name":"aveu-v1.9.1_armeabi-v7a.apk","browser_download_url":"https://x/arm","state":"uploaded","digest":"sha256:${"c".repeat(64)}","size":60},
          {"name":"aveu-tv-v1.9.1.apk","browser_download_url":"https://x/tv","state":"uploaded","digest":"sha256:${"d".repeat(64)}","size":90},
          {"name":"aveu-tv-v1.9.1_x86_64.apk","browser_download_url":"https://x/tv-x86","state":"uploaded"}
        ]}
        """.trimIndent(),
    ).jsonObject

    @Test
    fun `the device ABI split wins over the universal APK`() {
        val asset = AppUpdateChecker.selectUpdateApk(release, listOf("arm64-v8a", "armeabi-v7a"), "aveu-")
        assertEquals("aveu-v1.9.1_arm64-v8a.apk", asset?.name)
        assertEquals("https://x/arm64", asset?.url)
        assertEquals("b".repeat(64), asset?.sha256)
        assertEquals(70L, asset?.size)
    }

    @Test
    fun `the universal APK is the fallback when no ABI matches`() {
        val asset = AppUpdateChecker.selectUpdateApk(release, listOf("x86_64"), "aveu-")
        assertEquals("aveu-v1.9.1.apk", asset?.name)
    }

    @Test
    fun `the TV APK is never selected by the phone prefix`() {
        val phone = AppUpdateChecker.selectUpdateApk(release, listOf("x86_64"), "aveu-")
        val tv = AppUpdateChecker.selectUpdateApk(release, listOf("x86_64"), "aveu-tv-")
        assertEquals("aveu-v1.9.1.apk", phone?.name)
        assertEquals("aveu-tv-v1.9.1_x86_64.apk", tv?.name)
        assertNull(AppUpdateChecker.selectUpdateApk(release, emptyList(), "NoSuchPrefix-"))
    }

    @Test
    fun `nightly channel also finds stable updates and skips model releases`() {
        val feed = JsonArray(listOf(
            releaseEntry("AIModels", prerelease = true),
            releaseEntry("v1.0.1-nightly.10", prerelease = true),
            releaseEntry("v1.0.1", prerelease = false),
        ))
        val update = AppUpdateChecker.selectUpdate(feed, "1.0.0", emptyList(), "aveu-", true, 1) {
            if (it == "v1.0.1") 3 else 2
        }
        assertEquals("1.0.1", update?.version)
    }

    @Test
    fun `nightlies remain opt-in and do not downgrade an equal stable version`() {
        val feed = JsonArray(listOf(releaseEntry("v1.0.1-nightly.1", prerelease = true)))
        assertNull(AppUpdateChecker.selectUpdate(feed, "1.0.0", emptyList(), "aveu-", false, 1) { 2 })
        assertNull(AppUpdateChecker.selectUpdate(feed, "1.0.1", emptyList(), "aveu-", true, 2) { 2 })
        assertEquals(
            "1.0.1-nightly.1",
            AppUpdateChecker.selectUpdate(feed, "1.0.0", emptyList(), "aveu-", true, 1) { 2 }?.version,
        )
    }

    @Test
    fun `nightly can move to stable and back without offering a downgrade`() {
        val nightlyOne = releaseEntry("v1.0.1-nightly.1", prerelease = true)
        val sameVersionNightly = releaseEntry("v1.0.1-nightly.2", prerelease = true)
        val stableTwo = releaseEntry("v1.0.2", prerelease = false)
        val nightlyTwo = releaseEntry("v1.0.2-nightly.3", prerelease = true)
        val codes = mapOf("v1.0.1-nightly.1" to 9, "v1.0.1-nightly.2" to 10, "v1.0.2" to 11, "v1.0.2-nightly.3" to 12)

        fun select(current: String, code: Int, includeNightly: Boolean, vararg candidates: JsonObject) =
            AppUpdateChecker.selectUpdate(
                payload = JsonArray(candidates.toList()),
                currentVersion = current,
                supportedAbis = emptyList(),
                apkPrefix = "aveu-",
                includeNightly = includeNightly,
                currentBuildCode = code,
                releaseBuildCode = codes::get,
            )?.version

        assertEquals("1.0.1-nightly.1", select("1.0.1", 8, true, nightlyOne))
        assertEquals("1.0.1-nightly.2", select("1.0.1-nightly.1", 9, true, sameVersionNightly))
        assertEquals("1.0.2", select("1.0.1-nightly.1", 9, false, nightlyTwo, stableTwo))
        assertEquals("1.0.2-nightly.3", select("1.0.2", 11, true, nightlyTwo))

        assertNull(select("1.0.1-nightly.5", 12, true, stableTwo))
        assertNull(select("1.0.1", 12, true, nightlyTwo))
        assertNull(select("1.0.1", 8, true, releaseEntry("v1.0.4", prerelease = false)))
    }

    @Test
    fun `published stable build is hidden from a higher nightly build`() {
        val stable = releaseEntry("v1.0.1", prerelease = false)
        assertNull(AppUpdateChecker.selectUpdate(stable, "1.0.1-nightly.5", emptyList(), "aveu-", false, 6) { 2 })
        assertEquals("1.0.1", AppUpdateChecker.selectUpdate(stable, "1.0.0", emptyList(), "aveu-", false, 1) { 2 }?.version)
    }

    private fun releaseEntry(tag: String, prerelease: Boolean): JsonObject = JsonObject(
        release + mapOf(
            "tag_name" to JsonPrimitive(tag),
            "html_url" to JsonPrimitive("https://x/releases/$tag"),
            "prerelease" to JsonPrimitive(prerelease),
        ),
    )

    @Test
    fun `a different or unreadable package is refused, never thrown`() {
        assertEquals(true, AppUpdateChecker.isExpectedPackage("app.aveu.night", "app.aveu.night"))
        // A dev build offered the release APK.
        assertEquals(false, AppUpdateChecker.isExpectedPackage("app.aveu.night", "com.dev.aveu"))
        assertEquals(false, AppUpdateChecker.isExpectedPackage(null, "app.aveu.night"))
    }

    @Test
    fun `publisher key must match or be in the authorized signing history`() {
        assertEquals(
            true,
            AppUpdateChecker.signerSetsAllowUpdate(
                installedCurrent = setOf("old"),
                installedHistory = setOf("old"),
                installedHasMultipleSigners = false,
                candidateCurrent = setOf("old"),
                candidateHistory = setOf("old"),
                candidateHasMultipleSigners = false,
            ),
        )
        assertEquals(
            true,
            AppUpdateChecker.signerSetsAllowUpdate(
                installedCurrent = setOf("old"),
                installedHistory = setOf("old"),
                installedHasMultipleSigners = false,
                candidateCurrent = setOf("new"),
                candidateHistory = setOf("old", "new"),
                candidateHasMultipleSigners = false,
            ),
        )
        assertEquals(
            false,
            AppUpdateChecker.signerSetsAllowUpdate(
                installedCurrent = setOf("debug"),
                installedHistory = setOf("debug"),
                installedHasMultipleSigners = false,
                candidateCurrent = setOf("release"),
                candidateHistory = setOf("release"),
                candidateHasMultipleSigners = false,
            ),
        )
    }
}
