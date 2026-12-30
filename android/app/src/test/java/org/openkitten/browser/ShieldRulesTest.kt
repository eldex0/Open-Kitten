package org.openkitten.browser

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class ShieldRulesTest {
    private val sample = """
        ! sample list
        ||ads.example.com^
        ||tracker.example.net/pixel.js${'$'}third-party
        @@||ads.example.com/ok^
        /ads/banner*.gif
        example.org##.promo-box
        example.org##.keep-me
        example.org#@#.keep-me
        ~news.example.org##.cookie-wall
        ##.adsbygoogle
        /^regex$/
        ||sponsor.example.com^${'$'}badoption
    """.trimIndent()

    @Test
    fun hostRulesMatchTheDomainAndItsSubdomainsOnly() {
        val rules = ShieldRules.parse(sample)
        assertTrue(rules.blocks("https://ads.example.com/a.js", "https://site.test/", ResourceKind.SCRIPT))
        assertTrue(rules.blocks("https://cdn.ads.example.com/a.js", "https://site.test/", ResourceKind.SCRIPT))
        assertFalse(rules.blocks("https://ads.example.com.example.info/a.js", "https://site.test/", ResourceKind.SCRIPT))
        assertFalse(rules.blocks("https://example.com/a.js", "https://site.test/", ResourceKind.SCRIPT))
    }

    @Test
    fun emptyPageUrlMeansAFirstPartyNavigation() {
        val rules = ShieldRules.parse(sample)
        assertTrue(rules.blocks("https://ads.example.com/", "", ResourceKind.DOCUMENT))
        assertFalse(rules.blocks("https://tracker.example.net/pixel.js", "", ResourceKind.DOCUMENT))
        assertTrue(rules.blocks("https://tracker.example.net/pixel.js", "https://news.test/", ResourceKind.SCRIPT))
        assertFalse(rules.blocks("https://tracker.example.net/pixel.js", "https://tracker.example.net/", ResourceKind.SCRIPT))
    }

    @Test
    fun exceptionsWildcardsAndUnknownOptionsApply() {
        val rules = ShieldRules.parse(sample)
        assertFalse(rules.blocks("https://ads.example.com/ok/1.js", "https://site.test/", ResourceKind.SCRIPT))
        assertTrue(rules.blocks("https://ads.example.com/a.js", "https://site.test/", ResourceKind.XHR))
        assertTrue(rules.blocks("https://site.test/ads/banner-300.gif", "https://site.test/", ResourceKind.IMAGE))
        assertFalse(rules.blocks("https://site.test/ads/banner-300.png", "https://site.test/", ResourceKind.IMAGE))
        assertFalse(rules.blocks("https://sponsor.example.com/a", "https://site.test/", ResourceKind.SCRIPT))
        assertFalse(rules.blocks("https://anything.test/regex", "https://site.test/", ResourceKind.SCRIPT))
        assertEquals(4, rules.networkRuleCount)
    }

    @Test
    fun domainOptionScopesARuleToPageHosts() {
        val rules = ShieldRules.parse("||cdn.example^${'$'}domain=ok.example|~other.ok.example\n")
        assertTrue(rules.blocks("https://cdn.example/app.js", "https://ok.example/", ResourceKind.SCRIPT))
        assertFalse(rules.blocks("https://cdn.example/app.js", "https://other.example/", ResourceKind.SCRIPT))
        assertFalse(rules.blocks("https://cdn.example/app.js", "https://other.ok.example/", ResourceKind.SCRIPT))
    }

    @Test
    fun resourceTypesComeFromTheExtension() {
        assertEquals(ResourceKind.SCRIPT, ShieldRules.resourceKind("https://a.test/x/app.js?v=2"))
        assertEquals(ResourceKind.STYLESHEET, ShieldRules.resourceKind("https://a.test/style.CSS"))
        assertEquals(ResourceKind.IMAGE, ShieldRules.resourceKind("https://a.test/pic.webp"))
        assertEquals(ResourceKind.FONT, ShieldRules.resourceKind("https://a.test/f.woff2"))
        assertEquals(ResourceKind.MEDIA, ShieldRules.resourceKind("https://a.test/v.mp4"))
        assertEquals(ResourceKind.OTHER, ShieldRules.resourceKind("https://a.test/api/data"))
    }

    @Test
    fun cosmeticRulesAreScopedByDomainWithExceptions() {
        val rules = ShieldRules.parse(sample)
        val css = rules.cosmeticCss("https://example.org/page")
        assertTrue(css.contains(".promo-box{display:none !important}"))
        assertTrue(css.contains(".adsbygoogle{display:none !important}"))
        assertFalse(css.contains(".keep-me"))
        assertFalse(rules.cosmeticCss("https://news.example.org/").contains(".cookie-wall"))
        assertTrue(rules.cosmeticCss("https://blog.example.org/").contains(".cookie-wall"))
    }

    @Test
    fun cosmeticSelectorsCannotBreakOutOfTheStylesheet() {
        val rules = ShieldRules.parse("##.ok\n##.bad{color:red}\n##<script>\n")
        val css = rules.cosmeticCss("https://site.test/")
        assertTrue(css.contains(".ok"))
        assertFalse(css.contains("bad"))
        assertFalse(css.contains("script"))
    }

    @Test
    fun internalPagesGetNoCosmeticCss() {
        val rules = ShieldRules.parse("##.ad")
        assertEquals("", rules.cosmeticCss("kitten://home"))
        assertFalse(rules.blocks("kitten://home", "kitten://home", ResourceKind.DOCUMENT))
    }

    @Test
    fun theBundledListShipsFiltersAndCosmeticRules() {
        val list = File("src/main/assets/shields_list.txt").readText()
        val rules = ShieldRules.parse(list)
        assertTrue(rules.ruleCount > 40)
        assertTrue(rules.blocks("https://stats.doubleclick.net/x", "https://site.test/", ResourceKind.XHR))
        assertTrue(rules.blocks("https://www.google-analytics.com/analytics.js", "https://site.test/", ResourceKind.SCRIPT))
        assertFalse(rules.blocks("https://example.org/app.js", "https://example.org/", ResourceKind.SCRIPT))
        assertTrue(rules.cosmeticCss("https://example.org/").contains(".adsbygoogle"))
    }
}
