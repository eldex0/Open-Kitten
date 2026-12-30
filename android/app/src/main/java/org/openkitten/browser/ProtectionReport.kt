package org.openkitten.browser

import android.content.Context
import org.json.JSONObject
import java.time.LocalDate
import java.util.Locale

internal fun normalizeHost(host: String?): String =
    host.orEmpty().trimEnd('.').lowercase(Locale.ROOT)

internal class PageProtection(val page: String, val host: String) {
    private val counts = mutableMapOf<String, Int>()

    @Synchronized fun record(domain: String) {
        counts[domain] = (counts[domain] ?: 0) + 1
    }

    @Synchronized fun domains(): Map<String, Int> = counts.toMap()
}

internal class ProtectionReport(context: Context) {
    private val preferences = context.getSharedPreferences("protection_report", Context.MODE_PRIVATE)
    private val days = mutableMapOf<Long, MutableMap<String, Int>>()

    init {
        val saved = runCatching { JSONObject(preferences.getString("days", "{}") ?: "{}") }.getOrNull()
        saved?.let { json ->
            json.keys().forEach { key ->
                val date = key.toLongOrNull() ?: return@forEach
                val values = json.optJSONObject(key) ?: return@forEach
                days[date] = values.keys().asSequence().associateWith { values.optInt(it) }
                    .filterValues { it > 0 }.toMutableMap()
            }
        }
    }

    @Synchronized fun record(domain: String) {
        val today = LocalDate.now().toEpochDay()
        trim(today)
        val day = days.getOrPut(today) { mutableMapOf() }
        day[domain] = (day[domain] ?: 0) + 1
    }

    @Synchronized fun recentDomains(): Map<String, Int> {
        trim(LocalDate.now().toEpochDay())
        val total = mutableMapOf<String, Int>()
        days.values.forEach { day ->
            day.forEach { (domain, count) -> total[domain] = (total[domain] ?: 0) + count }
        }
        return total
    }

    @Synchronized fun save() {
        trim(LocalDate.now().toEpochDay())
        val data = JSONObject()
        days.forEach { (date, counts) -> data.put(date.toString(), JSONObject(counts)) }
        preferences.edit().putString("days", data.toString()).apply()
    }

    private fun trim(today: Long) {
        days.keys.retainAll { it in (today - 29)..today }
    }
}
