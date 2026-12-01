package app.aveu.night

import app.aveu.night.data.Http
import io.ktor.client.request.get
import okhttp3.Request
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertNotNull
import org.junit.Test
import java.io.IOException
import kotlinx.coroutines.runBlocking

class OfflineOnlyModeTest {
    @Test
    fun offlineOnlyBlocksRequestsBeforeTheyReachTheNetwork() {
        val server = MockWebServer()
        server.start()
        server.enqueue(MockResponse().setBody("online"))
        try {
            Http.setOfflineOnly(true)
            assertThrows(IOException::class.java) {
                Http.client.newCall(Request.Builder().url(server.url("/" )).build()).execute().use { it.body?.string() }
            }
            assertEquals(0, server.requestCount)
        } finally {
            Http.setOfflineOnly(false)
            server.shutdown()
        }
    }

    @Test
    fun offlineOnlyBlocksIndependentKtorClientsToo() {
        val server = MockWebServer()
        server.start()
        server.enqueue(MockResponse().setBody("online"))
        val client = Http.createClient()
        try {
            Http.setOfflineOnly(true)
            val failure = runCatching {
                runBlocking { client.get(server.url("/").toString()) }
            }.exceptionOrNull()
            assertNotNull(failure)
            assertEquals(0, server.requestCount)
        } finally {
            Http.setOfflineOnly(false)
            client.close()
            server.shutdown()
        }
    }
}
