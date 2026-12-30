package org.openkitten.browser

import android.content.Context
import org.json.JSONException
import org.json.JSONObject

internal class Bookmarks(context: Context) {
    private val preferences = context.getSharedPreferences("bookmarks", Context.MODE_PRIVATE)
    private val entries = try {
        JSONObject(preferences.getString("pages", "{}") ?: "{}")
    } catch (_: JSONException) {
        JSONObject()
    }

    fun all(): List<Pair<String, String>> =
        entries.keys().asSequence().map { it to entries.getString(it) }
            .sortedBy { it.second.lowercase() }.toList()

    fun contains(url: String): Boolean = entries.has(url)

    fun toggle(url: String, title: String): Boolean {
        val added = !contains(url)
        if (added) entries.put(url, title) else entries.remove(url)
        preferences.edit().putString("pages", entries.toString()).apply()
        return added
    }
}
