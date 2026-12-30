package org.openkitten.browser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NavigationTest {
    @Test
    fun opensHostsAndSearchesOtherText() {
        assertEquals("https://example.org", Navigation.destination(" example.org "))
        assertEquals("https://example.org/path", Navigation.destination("//example.org/path"))
        assertEquals("http://localhost:8000", Navigation.destination("http://localhost:8000"))
        assertEquals("https://duckduckgo.com/?q=chat+priv%C3%A9", Navigation.destination("chat privé"))
        assertNull(Navigation.destination(" "))
    }

    @Test
    fun rejectsUnsupportedSchemesCredentialsAndInvalidHosts() {
        for (input in listOf(
            "javascript:alert(1)", "file:///tmp/test", "content://test/path", "data:text/html,test",
            "https://user:pass@example.org", "https:///missing-host", "https://example.org:70000",
        )) {
            assertNull(input, Navigation.destination(input))
        }
    }

    @Test
    fun stripsTrackingParametersWithoutReencodingTheUrl() {
        assertEquals(
            "https://example.org/p?q=a%2Bb&q=c#frag?keep=true",
            Navigation.clean("https://example.org/p?UTM_source=feed&q=a%2Bb&q=c&fbclid=1#frag?keep=true"),
        )
        assertEquals("https://example.org/#part", Navigation.clean("https://example.org/?gclid=1#part"))
        assertEquals("https://example.org/#part?utm_source=x", Navigation.clean("https://example.org/#part?utm_source=x"))
    }

    @Test
    fun matchesTrackerDomainsAtLabelBoundariesAndUpgradesHttp() {
        assertEquals("doubleclick.net", Navigation.trackerDomain("Ads.DoubleClick.net."))
        assertNull(Navigation.trackerDomain("notdoubleclick.net"))
        assertNull(Navigation.trackerDomain("doubleclick.net.example.org"))
        assertEquals("https://example.org/a?b=1", Navigation.upgradeToHttps("http://example.org/a?b=1"))
        assertEquals("https://example.org/", Navigation.upgradeToHttps("HTTP://example.org/"))
        assertNull(Navigation.upgradeToHttps("https://example.org/"))
        assertNull(Navigation.upgradeToHttps("kitten://home"))
        assertEquals("http://example.org/", Navigation.downgradeToHttp("https://example.org/"))
        assertNull(Navigation.downgradeToHttp("http://example.org/"))
        val url = "https://example.org/?utm_medium=demo"
        assertEquals(url, Navigation.destination(url, removeTracking = false))
    }

    @Test
    fun downloadNamesNeverEscapeTheDownloadFolder() {
        assertEquals("archive.zip", Navigation.safeDownloadName("../../archive.zip"))
        assertEquals("a_b.txt", Navigation.safeDownloadName("a/b.txt"))
        assertEquals("telechargement", Navigation.safeDownloadName(".."))
        assertEquals("telechargement", Navigation.safeDownloadName("/"))
        assertEquals("telechargement", Navigation.safeDownloadName("  \n"))
    }

    @Test
    fun searchesUseTheChosenEngineAndFallBackToDuckDuckGo() {
        assertEquals(
            "https://www.google.com/search?q=chat+priv%C3%A9",
            Navigation.destination("chat privé", searchEngine = Navigation.SearchEngine.GOOGLE),
        )
        assertEquals(
            "https://www.bing.com/search?q=hello",
            Navigation.destination("hello", searchEngine = Navigation.SearchEngine.from("bing")),
        )
        assertEquals(Navigation.SearchEngine.DUCKDUCKGO, Navigation.SearchEngine.from("unknown"))
        assertEquals("https://example.org", Navigation.destination("example.org", searchEngine = Navigation.SearchEngine.GOOGLE))
    }

    @Test
    fun desktopUserAgentKeepsTheChromeVersionAndDropsMobile() {
        val mobile = "Mozilla/5.0 (Linux; Android 14; K) AppleWebKit/537.36 (KHTML, like Gecko) " +
            "Version/4.0 Chrome/130.0.6723.58 Mobile Safari/537.36"
        val ua = Navigation.desktopUserAgent(mobile)
        assertTrue(ua.contains("Chrome/130.0.0.0"))
        assertTrue(ua.contains("X11; Linux x86_64"))
        assertTrue(!ua.contains("Mobile"))
        assertTrue(Navigation.desktopUserAgent("unknown").contains("Chrome/"))
    }
}
