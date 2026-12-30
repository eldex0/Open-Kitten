package org.openkitten.browser

import java.util.Locale

/** The resource type shown to the filter engine, guessed from the URL path. */
internal enum class ResourceKind {
    DOCUMENT, SCRIPT, IMAGE, STYLESHEET, XHR, MEDIA, FONT, OTHER;

    companion object {
        fun fromOption(name: String): ResourceKind? = when (name) {
            "document", "doc" -> ResourceKind.DOCUMENT
            "script" -> ResourceKind.SCRIPT
            "image", "img" -> ResourceKind.IMAGE
            "stylesheet", "css" -> ResourceKind.STYLESHEET
            "xmlhttprequest", "xhr" -> ResourceKind.XHR
            "media" -> ResourceKind.MEDIA
            "font" -> ResourceKind.FONT
            "other", "subdocument", "frame" -> ResourceKind.OTHER
            else -> null
        }
    }
}

/**
 * Brave-style shield engine: the Adblock Plus subset used by the Windows list.
 * Network rules block ads and trackers, cosmetic rules hide page elements.
 * A rule with an unknown option is dropped, never widened; regular expressions
 * and procedural selectors are ignored.
 */
internal class ShieldRules private constructor(
    private val blocking: List<NetworkRule>,
    private val exceptions: List<NetworkRule>,
    private val cosmetic: List<CosmeticRule>,
) {
    val ruleCount: Int get() = blocking.size + exceptions.size + cosmetic.size
    val networkRuleCount: Int get() = blocking.size + exceptions.size

    /** `true` when `url` must be blocked on a page from `pageUrl`. */
    fun blocks(url: String, pageUrl: String, kind: ResourceKind = resourceKind(url)): Boolean {
        val lower = url.lowercase(Locale.ROOT)
        if (!lower.startsWith("http://") && !lower.startsWith("https://")) return false
        val host = hostOf(lower)
        if (host.isEmpty()) return false
        val pageHost = hostOf(pageUrl.lowercase(Locale.ROOT))
        if (exceptions.any { it.matches(lower, host, pageHost, kind) }) return false
        return blocking.any { it.matches(lower, host, pageHost, kind) }
    }

    /** The element-hiding stylesheet for a page; empty for non-web URLs. */
    fun cosmeticCss(pageUrl: String): String {
        val host = hostOf(pageUrl.lowercase(Locale.ROOT))
        if (host.isEmpty()) return ""
        val hidden = cosmetic.filter { it.exception && it.appliesTo(host) }
            .map { it.selector }.toSet()
        val seen = mutableSetOf<String>()
        val css = StringBuilder()
        cosmetic.forEach { rule ->
            if (rule.exception || rule.selector in hidden || !rule.appliesTo(host)) return@forEach
            if (!seen.add(rule.selector)) return@forEach
            if (css.length + rule.selector.length + 32 > MAX_COSMETIC_BYTES) return css.toString()
            css.append(rule.selector).append("{display:none !important}\n")
        }
        return css.toString()
    }

    companion object {
        const val BUNDLED_ASSET = "shields_list.txt"

        fun hostOf(url: String): String = SiteShields.hostOf(url) ?: ""

        /** Guesses the resource type from the URL path; WebView exposes no type. */
        fun resourceKind(target: String): ResourceKind {
            val path = target.substringBefore('#').substringBefore('?').lowercase(Locale.ROOT)
            return when (path.substringAfterLast('.', "")) {
                "js", "mjs", "cjs" -> ResourceKind.SCRIPT
                "css" -> ResourceKind.STYLESHEET
                "png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "bmp", "avif" -> ResourceKind.IMAGE
                "woff", "woff2", "ttf", "otf", "eot" -> ResourceKind.FONT
                "mp4", "webm", "mp3", "ogg", "wav", "m4a", "m4v", "mov" -> ResourceKind.MEDIA
                else -> ResourceKind.OTHER
            }
        }

        /** Compiles a filter list. Invalid or unsupported lines are skipped. */
        fun parse(list: String): ShieldRules {
            val blocking = mutableListOf<NetworkRule>()
            val exceptions = mutableListOf<NetworkRule>()
            val cosmetic = mutableListOf<CosmeticRule>()
            list.lineSequence().forEach { raw ->
                val line = raw.trim()
                if (line.isEmpty() || line.startsWith("!") || line.startsWith("[")) return@forEach
                val cosmeticRule = parseCosmetic(line)
                if (cosmeticRule != null) {
                    cosmetic.add(cosmeticRule)
                    return@forEach
                }
                val network = parseNetwork(line) ?: return@forEach
                if (network.second) exceptions.add(network.first) else blocking.add(network.first)
            }
            return ShieldRules(blocking, exceptions, cosmetic)
        }
    }
}

private const val MAX_COSMETIC_BYTES = 60_000
private const val MAX_SELECTOR_LENGTH = 200

private sealed class Token {
    object Any : Token()
    object Sep : Token()
    data class Ch(val value: Char) : Token()
}

private class NetworkRule(
    val tokens: List<Token>,
    val hostAnchor: Boolean,
    val startAnchor: Boolean,
    val endAnchor: Boolean,
    val thirdParty: Boolean?,
    val kinds: List<ResourceKind>,
    val domains: List<String>,
    val excludedDomains: List<String>,
) {
    fun matches(url: String, host: String, pageHost: String, kind: ResourceKind): Boolean {
        if (kinds.isNotEmpty() && kind !in kinds) return false
        if (thirdParty != null) {
            val third = pageHost.isNotEmpty() &&
                !domainMatches(host, pageHost) && !domainMatches(pageHost, host)
            if (third != thirdParty) return false
        }
        if (!domainsAllow(domains, excludedDomains, pageHost)) return false
        if (hostAnchor) {
            val offset = hostOffset(url) ?: return false
            val starts = mutableListOf(offset)
            for (index in offset until url.length) if (url[index] == '.') starts.add(index + 1)
            return starts.any { start -> matchFrom(tokens, url.substring(start), endAnchor) }
        }
        if (startAnchor) return matchFrom(tokens, url, endAnchor)
        for (index in 0..url.length) {
            if (matchFrom(tokens, url.substring(index), endAnchor)) return true
        }
        return false
    }
}

private class CosmeticRule(
    val selector: String,
    val domains: List<String>,
    val excludedDomains: List<String>,
    val exception: Boolean,
) {
    fun appliesTo(host: String): Boolean = domainsAllow(domains, excludedDomains, host)
}

private fun isSeparator(ch: Char): Boolean =
    !(ch in 'a'..'z' || ch in 'A'..'Z' || ch in '0'..'9' || ch == '_' || ch == '-' || ch == '.' || ch == '%')

private fun domainMatches(host: String, domain: String): Boolean =
    domain.isNotEmpty() && (host == domain || host.endsWith(".$domain"))

private fun domainsAllow(domains: List<String>, excluded: List<String>, host: String): Boolean {
    if (excluded.any { domainMatches(host, it) }) return false
    return domains.isEmpty() || domains.any { domainMatches(host, it) }
}

private fun walk(tokens: List<Token>, position: Int, text: String, index: Int, endAnchor: Boolean): Boolean {
    if (position == tokens.size) return !endAnchor || index == text.length
    return when (val token = tokens[position]) {
        Token.Any -> (index..text.length).any { walk(tokens, position + 1, text, it, endAnchor) }
        Token.Sep -> when {
            index == text.length -> walk(tokens, position + 1, text, index, endAnchor)
            isSeparator(text[index]) -> walk(tokens, position + 1, text, index + 1, endAnchor)
            else -> false
        }
        is Token.Ch -> index < text.length && text[index] == token.value &&
            walk(tokens, position + 1, text, index + 1, endAnchor)
    }
}

private fun matchFrom(tokens: List<Token>, text: String, endAnchor: Boolean): Boolean =
    walk(tokens, 0, text, 0, endAnchor)

/** Byte offset of the host inside a URL with a scheme. */
private fun hostOffset(url: String): Int? {
    val marker = url.indexOf("://")
    if (marker < 0) return null
    val schemeEnd = marker + 3
    val rest = url.substring(schemeEnd)
    val authorityLength = rest.indexOfFirst { it == '/' || it == '?' || it == '#' }
    val authority = if (authorityLength < 0) rest else rest.substring(0, authorityLength)
    val at = authority.lastIndexOf('@')
    return schemeEnd + if (at < 0) 0 else at + 1
}

private fun parseDomains(part: String): Pair<List<String>, List<String>> {
    val domains = mutableListOf<String>()
    val excluded = mutableListOf<String>()
    part.split(',', '|').forEach { raw ->
        val entry = raw.trim().trimStart('.').lowercase(Locale.ROOT)
        if (entry.isEmpty()) return@forEach
        if (entry.startsWith("~")) {
            val rest = entry.substring(1)
            if (rest.isNotEmpty()) excluded.add(rest)
        } else {
            domains.add(entry)
        }
    }
    return domains to excluded
}

private fun parseCosmetic(line: String): CosmeticRule? {
    if (line.contains("#?#") || line.contains("#$#") || line.contains("#+#")) return null
    val exceptionAt = line.indexOf("#@#")
    val normalAt = line.indexOf("##")
    val (domainsPart, selector, exception) = when {
        exceptionAt >= 0 -> Triple(line.substring(0, exceptionAt), line.substring(exceptionAt + 3), true)
        normalAt >= 0 -> Triple(line.substring(0, normalAt), line.substring(normalAt + 2), false)
        else -> return null
    }
    val clean = selector.trim()
    if (clean.isEmpty() || clean.length > MAX_SELECTOR_LENGTH) return null
    if (clean.any { it == '{' || it == '}' || it == '<' || it == '>' || it == '`' || it == '\\' || it == '\n' || it == '\r' }) {
        return null
    }
    val (domains, excluded) = parseDomains(domainsPart)
    return CosmeticRule(clean, domains, excluded, exception)
}

private fun parseNetwork(line: String): Pair<NetworkRule, Boolean>? {
    if (line.length > 2 && line.startsWith("/") && line.endsWith("/")) return null
    val exception = line.startsWith("@@")
    val body = if (exception) line.substring(2) else line
    val dollar = body.lastIndexOf('$')
    val pattern = if (dollar >= 0) body.substring(0, dollar) else body
    val options = if (dollar >= 0) body.substring(dollar + 1) else null

    var thirdParty: Boolean? = null
    val kinds = mutableListOf<ResourceKind>()
    val domains = mutableListOf<String>()
    val excludedDomains = mutableListOf<String>()
    if (options != null) {
        options.split(',').forEach { raw ->
            val option = raw.trim()
            when {
                option.isEmpty() || option == "important" -> {}
                option == "third-party" || option == "3p" -> thirdParty = true
                option == "~third-party" || option == "first-party" || option == "1p" -> thirdParty = false
                option.startsWith("domain=") -> {
                    val (included, excluded) = parseDomains(option.substring("domain=".length))
                    domains.addAll(included)
                    excludedDomains.addAll(excluded)
                }
                else -> {
                    val kind = ResourceKind.fromOption(option) ?: return null
                    kinds.add(kind)
                }
            }
        }
    }
    var rest = pattern
    var hostAnchor = false
    var startAnchor = false
    var endAnchor = false
    when {
        rest.startsWith("||") -> {
            hostAnchor = true
            rest = rest.substring(2)
        }
        rest.startsWith("|") -> {
            startAnchor = true
            rest = rest.substring(1)
        }
    }
    if (rest.endsWith("|")) {
        endAnchor = true
        rest = rest.substring(0, rest.length - 1)
    }
    if (rest.isEmpty()) return null
    val tokens = mutableListOf<Token>()
    var wildcards = 0
    rest.forEach { ch ->
        when (ch) {
            '*' -> {
                wildcards++
                if (wildcards > 4) return null
                tokens.add(Token.Any)
            }
            '^' -> tokens.add(Token.Sep)
            else -> tokens.add(Token.Ch(ch.lowercaseChar()))
        }
    }
    if (tokens.all { it === Token.Any }) return null
    val rule = NetworkRule(
        tokens, hostAnchor, startAnchor, endAnchor, thirdParty, kinds, domains, excludedDomains,
    )
    return rule to exception
}
