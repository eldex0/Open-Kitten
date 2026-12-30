package org.openkitten.browser

import android.content.Context
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

internal class BrowserState(context: Context) {
    data class Page(val url: String, val title: String = "", val group: String = "")
    data class Session(val pages: List<Page>, val selected: Int)

    private val preferences = context.getSharedPreferences("browser", Context.MODE_PRIVATE)
    private var visits = readPages("history")
    private var closed = readPages("closedTabs")

    var trackingProtection
        get() = preferences.getBoolean("trackingProtection", true)
        set(value) { preferences.edit().putBoolean("trackingProtection", value).apply() }

    /** Per-site shields; old exception lists are migrated on first read. */
    var shields: SiteShields
        get() = SiteShields.decode(
            preferences.getString("siteShields", null),
            preferences.getStringSet("trackingExceptions", emptySet()).orEmpty(),
        )
        set(value) {
            preferences.edit().putString("siteShields", value.encode()).remove("trackingExceptions").apply()
        }

    var httpsOnly
        get() = preferences.getBoolean("httpsOnly", true)
        set(value) { preferences.edit().putBoolean("httpsOnly", value).apply() }

    var searchEngine
        get() = preferences.getString("searchEngine", "duckduckgo") ?: "duckduckgo"
        set(value) { preferences.edit().putString("searchEngine", value).apply() }

    var tabGrid
        get() = preferences.getBoolean("tabGrid", true)
        set(value) { preferences.edit().putBoolean("tabGrid", value).apply() }

    var restoreTabs
        get() = preferences.getBoolean("restoreTabs", true)
        set(value) { preferences.edit().putBoolean("restoreTabs", value).apply() }

    var externalLinksInNewTab
        get() = preferences.getBoolean("externalLinksInNewTab", true)
        set(value) { preferences.edit().putBoolean("externalLinksInNewTab", value).apply() }

    /** Sites that asked for the desktop version. */
    fun desktopFor(url: String?): Boolean =
        SiteShields.hostOf(url.orEmpty())?.let { it in readHosts("siteDesktop") } ?: false

    fun setDesktopFor(url: String?, enabled: Boolean) {
        val host = SiteShields.hostOf(url.orEmpty()) ?: return
        val hosts = readHosts("siteDesktop").toMutableSet()
        if (enabled) hosts += host else hosts -= host
        preferences.edit().putString("siteDesktop", JSONArray(hosts.toList()).toString()).apply()
    }

    /** Text zoom in percent for a site; 100 when unset. */
    fun zoomFor(url: String?): Int {
        val host = SiteShields.hostOf(url.orEmpty()) ?: return DEFAULT_ZOOM
        val zoom = try {
            JSONObject(preferences.getString("siteZoom", "{}") ?: "{}").optInt(host, DEFAULT_ZOOM)
        } catch (_: JSONException) {
            DEFAULT_ZOOM
        }
        return zoom.coerceIn(MIN_ZOOM, MAX_ZOOM)
    }

    fun setZoomFor(url: String?, percent: Int) {
        val host = SiteShields.hostOf(url.orEmpty()) ?: return
        val zoom = percent.coerceIn(MIN_ZOOM, MAX_ZOOM)
        val stored = try {
            JSONObject(preferences.getString("siteZoom", "{}") ?: "{}")
        } catch (_: JSONException) {
            JSONObject()
        }
        if (zoom == DEFAULT_ZOOM) stored.remove(host) else stored.put(host, zoom)
        preferences.edit().putString("siteZoom", stored.toString()).apply()
    }

    private fun readHosts(key: String): Set<String> = try {
        val array = JSONArray(preferences.getString(key, "[]") ?: "[]")
        (0 until array.length()).mapNotNull { index -> array.optString(index).takeIf(String::isNotBlank) }.toSet()
    } catch (_: JSONException) {
        emptySet()
    }

    fun session() = if (restoreTabs) {
        Session(readPages("tabs", keepBlank = true), preferences.getInt("selected", 0))
    } else {
        Session(emptyList(), 0)
    }

    fun saveSession(pages: List<Page>, selected: Int) {
        if (restoreTabs) {
            preferences.edit().putString("tabs", encode(pages)).putInt("selected", selected).apply()
        } else {
            preferences.edit().remove("tabs").remove("selected").apply()
        }
    }

    fun closedTabs(): List<Page> = closed

    fun rememberClosed(pages: List<Page>) {
        closed = (pages.filter { Navigation.webUrl(it.url) != null } + closed).take(16)
        preferences.edit().putString("closedTabs", encode(closed)).apply()
    }

    fun removeClosed(index: Int) {
        closed = closed.filterIndexed { position, _ -> position != index }
        preferences.edit().putString("closedTabs", encode(closed)).apply()
    }

    fun history(): List<Page> = visits

    fun record(url: String, title: String) {
        val visit = Page(url, title)
        if (visits.firstOrNull() == visit) return
        visits = (listOf(visit) + visits.filterNot { it.url == url }).take(150)
        saveHistory()
    }

    fun clearHistory() {
        visits = emptyList()
        saveHistory()
    }

    private fun saveHistory() {
        preferences.edit().putString("history", encode(visits)).apply()
    }

    private fun readPages(key: String, keepBlank: Boolean = false): List<Page> = try {
        val array = JSONArray(preferences.getString(key, "[]") ?: "[]")
        (0 until array.length()).mapNotNull { index ->
            val entry = array.optJSONObject(index) ?: return@mapNotNull null
            val url = entry.optString("url")
            if (Navigation.webUrl(url) != null || keepBlank && url.isBlank()) {
                Page(url, entry.optString("title"), entry.optString("group"))
            } else {
                null
            }
        }
    } catch (_: JSONException) {
        emptyList()
    }

    private fun encode(pages: List<Page>): String = JSONArray().apply {
        pages.forEach { page ->
            put(JSONObject().put("url", page.url).put("title", page.title).put("group", page.group))
        }
    }.toString()

    companion object {
        const val MIN_ZOOM = 50
        const val MAX_ZOOM = 200
        const val ZOOM_STEP = 10
        const val DEFAULT_ZOOM = 100
    }
}
