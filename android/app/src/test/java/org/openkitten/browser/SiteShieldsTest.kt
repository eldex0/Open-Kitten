package org.openkitten.browser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SiteShieldsTest {
    @Test
    fun unknownSitesUseDefaults() {
        val shields = SiteShields()
        assertTrue(shields.isEnabled("example.org"))
        assertFalse(shields.scriptsBlocked("example.org"))
        assertTrue(shields.enabledFor("https://example.org/page"))
        assertTrue(shields.enabledFor("kitten://home"))
        assertEquals("example.org", SiteShields.hostOf("https://Example.ORG./x"))
        assertNull(SiteShields.hostOf("kitten://home"))
    }

    @Test
    fun shieldsTogglePerSiteAndScriptsFollowShields() {
        val shields = SiteShields()
        assertFalse(shields.toggle("a.example"))
        assertFalse(shields.isEnabled("a.example"))
        assertTrue(shields.isEnabled("b.example"))
        assertTrue(shields.toggleScripts("b.example"))
        assertTrue(shields.scriptsBlocked("b.example"))
        assertFalse(shields.toggle("b.example"))
        assertFalse(shields.scriptsBlocked("b.example"))
        assertTrue(shields.toggle("b.example"))
        assertTrue(shields.scriptsBlocked("b.example"))
    }

    @Test
    fun defaultsArePrunedAndRoundTripThroughEncoding() {
        val shields = SiteShields()
        shields.toggle("a.example")
        shields.toggle("a.example")
        assertEquals(0, shields.sites().size)
        shields.toggle("a.example")
        shields.toggleScripts("b.example")
        val decoded = SiteShields.decode(shields.encode())
        assertEquals(shields.sites(), decoded.sites())
        decoded.reset("a.example")
        assertTrue(decoded.isEnabled("a.example"))
    }

    @Test
    fun oldExceptionSetBecomesDisabledSites() {
        val migrated = SiteShields.decode(null, setOf("Old.Example."))
        assertFalse(migrated.isEnabled("old.example"))
        assertTrue(migrated.isEnabled("other.example"))
        assertTrue(SiteShields.decode("", emptySet()).sites().isEmpty())
    }

    @Test
    fun snapshotsAreIndependent() {
        val shields = SiteShields()
        val copy = shields.copy()
        copy.toggle("a.example")
        assertTrue(shields.isEnabled("a.example"))
        assertFalse(copy.isEnabled("a.example"))
    }
}
