package org.openkitten.browser

import java.net.URI
import java.net.URISyntaxException
import java.net.URLEncoder
import java.util.Locale

internal object Navigation {
    enum class SearchEngine(val id: String, val base: String) {
        DUCKDUCKGO("duckduckgo", "https://duckduckgo.com/?q="),
        GOOGLE("google", "https://www.google.com/search?q="),
        BING("bing", "https://www.bing.com/search?q="),
        ECOSIA("ecosia", "https://ecosia.org/search?q=");

        companion object {
            fun from(id: String?): SearchEngine = entries.firstOrNull { it.id == id } ?: DUCKDUCKGO
        }
    }

    private val scheme = Regex("^[a-z][a-z0-9+.-]*:", RegexOption.IGNORE_CASE)
    private val bareHost = Regex("^(?:localhost|[^/?#\\s:]+\\.[^/?#\\s:]+|\\[[0-9a-f:]+])(?::[0-9]+)?(?:[/?#].*)?$", RegexOption.IGNORE_CASE)
    // Same tracking key prefixes as the Windows security core.
    private val trackingKeys = listOf(
        "utm_", "fbclid", "gclid", "dclid", "msclkid", "mc_cid", "mc_eid",
        "igshid", "vero_id", "oly_anon_id", "oly_enc_id",
    )

    private val trackerHosts = listOf(
        "doubleclick.net", "google-analytics.com", "googletagmanager.com", "googlesyndication.com", "facebook.net",
    )

    fun destination(
        input: String,
        removeTracking: Boolean = true,
        searchEngine: SearchEngine = SearchEngine.DUCKDUCKGO,
    ): String? {
        val text = input.trim()
        val url = when {
            text.isEmpty() -> null
            text.startsWith("//") -> webUrl("https:$text")
            bareHost.matches(text) -> webUrl("https://$text")
            scheme.containsMatchIn(text) -> webUrl(text)
            else -> searchEngine.base + URLEncoder.encode(text, "UTF-8")
        }
        return if (removeTracking) url?.let(::clean) else url
    }

    fun trackerDomain(host: String?): String? {
        val domain = host?.lowercase(Locale.ROOT)?.trimEnd('.') ?: return null
        return trackerHosts.firstOrNull { domain == it || domain.endsWith(".$it") }
    }

    fun webUrl(text: String): String? {
        val url = try {
            URI(text)
        } catch (_: URISyntaxException) {
            return null
        }
        val protocol = url.scheme?.lowercase(Locale.ROOT)
        return text.takeIf {
            protocol in listOf("https", "http") && url.host != null && url.rawUserInfo == null &&
                (url.port == -1 || url.port in 1..65535)
        }
    }

    /** The HTTPS address to use instead of this plain HTTP one, or null. */
    fun upgradeToHttps(url: String): String? {
        val marker = url.indexOf("://")
        if (marker <= 0) return null
        if (!url.substring(0, marker).equals("http", ignoreCase = true)) return null
        return "https://" + url.substring(marker + 3)
    }

    /** The plain HTTP address to use instead of this HTTPS one, or null. */
    fun downgradeToHttp(url: String): String? {
        val marker = url.indexOf("://")
        if (marker <= 0) return null
        if (!url.substring(0, marker).equals("https", ignoreCase = true)) return null
        return "http://" + url.substring(marker + 3)
    }

    /** Safe file name for a download: never empty, never a path or a dot name. */
    fun safeDownloadName(suggested: String): String {
        val cleaned = suggested.map { ch ->
            if (ch in 'a'..'z' || ch in 'A'..'Z' || ch in '0'..'9' || ch == '.' || ch == '-' || ch == '_') {
                ch
            } else {
                '_'
            }
        }.joinToString("").trim('.', ' ', '_').take(120)
        return cleaned.ifEmpty { "telechargement" }
    }

    private val chromeVersion = Regex("""Chrome/(\d+)""")

    /** Desktop Chrome user agent matching the WebView's Chrome major version. */
    fun desktopUserAgent(defaultMobileUa: String): String {
        val major = chromeVersion.find(defaultMobileUa)?.groupValues?.get(1) ?: "120"
        return "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/$major.0.0.0 Safari/537.36"
    }

    fun clean(url: String): String {
        val beforeFragment = url.substringBefore('#')
        val query = beforeFragment.indexOf('?')
        if (query == -1) return url

        val parameters = beforeFragment.substring(query + 1).split('&')
        val kept = parameters.filterNot { parameter ->
            val key = parameter.substringBefore('=').lowercase(Locale.ROOT)
            trackingKeys.any(key::startsWith)
        }
        if (kept == parameters) return url
        val remainder = kept.joinToString("&")
        return beforeFragment.substring(0, query) +
            (if (remainder.isEmpty()) "" else "?$remainder") +
            url.substring(beforeFragment.length)
    }
}
