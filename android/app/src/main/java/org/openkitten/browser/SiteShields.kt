package org.openkitten.browser

import java.util.Locale

/** Shields state remembered for one site host. */
internal data class SiteShield(val enabled: Boolean = true, val blockScripts: Boolean = false)

/** Per-site shield overrides, following the Brave model. */
internal class SiteShields(private val sites: MutableMap<String, SiteShield> = mutableMapOf()) {
    fun state(host: String): SiteShield = sites[normalizeHost(host)] ?: SiteShield()

    /** `true` when shields are on for `host`. */
    fun isEnabled(host: String): Boolean = state(host).enabled

    /** `true` when JavaScript must be blocked for `host`. Shields off allow scripts. */
    fun scriptsBlocked(host: String): Boolean {
        val state = state(host)
        return state.enabled && state.blockScripts
    }

    /** `true` when shields are on for a whole URL (internal pages count as on). */
    fun enabledFor(url: String): Boolean = hostOf(url)?.let(::isEnabled) ?: true

    /** `true` when scripts are blocked for a whole URL. */
    fun scriptsBlockedFor(url: String): Boolean = hostOf(url)?.let(::scriptsBlocked) ?: false

    /** Flips shields for `host` and returns the new state. */
    fun toggle(host: String): Boolean {
        val key = normalizeHost(host)
        val next = !state(key).enabled
        sites[key] = state(key).copy(enabled = next)
        prune(key)
        return next
    }

    /** Flips the script switch for `host` and returns the new state. */
    fun toggleScripts(host: String): Boolean {
        val key = normalizeHost(host)
        val next = !state(key).blockScripts
        sites[key] = state(key).copy(blockScripts = next)
        prune(key)
        return next
    }

    /** Forgets the override for `host` (back to defaults). */
    fun reset(host: String) {
        sites.remove(normalizeHost(host))
    }

    /** Every site with a non-default state. */
    fun sites(): Map<String, SiteShield> = sites.toMap()

    /** An independent copy; the activity publishes it as one immutable snapshot. */
    fun copy(): SiteShields = SiteShields(sites.toMutableMap())

    /** One line per site: `host`, shields on/off, scripts blocked. */
    fun encode(): String = sites.entries.joinToString("\n") { (host, state) ->
        "$host\t${if (state.enabled) 1 else 0}\t${if (state.blockScripts) 1 else 0}"
    }

    /** Drops an entry equal to the defaults so the file stays small. */
    private fun prune(host: String) {
        if (sites[host] == SiteShield()) sites.remove(host)
    }

    companion object {
        /** Host of an HTTP or HTTPS page; null for internal pages and bad input. */
        fun hostOf(url: String): String? {
            val marker = url.indexOf("://")
            if (marker <= 0) return null
            val scheme = url.substring(0, marker).lowercase(Locale.ROOT)
            if (scheme != "http" && scheme != "https") return null
            val rest = url.substring(marker + 3)
            val authority = rest.takeWhile { it != '/' && it != '?' && it != '#' }.substringAfterLast('@')
            val host = if (authority.startsWith("[")) {
                authority.substringAfter('[').substringBefore(']')
            } else {
                authority.substringBefore(':')
            }
            return normalizeHost(host).takeIf { it.isNotEmpty() }
        }

        /** Reads saved overrides; blank input migrates the old exception set. */
        fun decode(raw: String?, legacyDisabled: Set<String> = emptySet()): SiteShields {
            val sites = mutableMapOf<String, SiteShield>()
            if (raw.isNullOrBlank()) {
                legacyDisabled.forEach { host ->
                    val key = normalizeHost(host)
                    if (key.isNotEmpty()) sites[key] = SiteShield(enabled = false)
                }
                return SiteShields(sites)
            }
            raw.lines().forEach { line ->
                val parts = line.split('\t')
                if (parts.size != 3) return@forEach
                val key = normalizeHost(parts[0])
                if (key.isEmpty()) return@forEach
                val state = SiteShield(parts[1] == "1", parts[2] == "1")
                if (state != SiteShield()) sites[key] = state
            }
            return SiteShields(sites)
        }
    }
}
