package org.openkitten.browser

import org.jsoup.Jsoup
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI

internal data class ReadingPage(val title: String, val paragraphs: List<String>) {
    companion object {
        private const val MAX_BYTES = 5 * 1024 * 1024
        private const val MAX_REDIRECTS = 5

        fun load(input: String): ReadingPage {
            var url = Navigation.webUrl(input) ?: throw IOException("Unsupported address")
            repeat(MAX_REDIRECTS + 1) {
                val connection = URI(url).toURL().openConnection() as HttpURLConnection
                try {
                    connection.instanceFollowRedirects = false
                    connection.connectTimeout = 8_000
                    connection.readTimeout = 8_000
                    connection.useCaches = false
                    connection.setRequestProperty("Accept", "text/html, application/xhtml+xml")
                    val status = connection.responseCode
                    if (status in setOf(301, 302, 303, 307, 308)) {
                        val location = connection.getHeaderField("Location") ?: throw IOException("Missing redirect")
                        val next = URI(url).resolve(location).toString()
                        if (url.startsWith("https:", true) && !next.startsWith("https:", true)) {
                            throw IOException("Insecure redirect")
                        }
                        url = Navigation.webUrl(next) ?: throw IOException("Unsupported redirect")
                    } else {
                        if (status !in 200..299) throw IOException("HTTP error")
                        return read(connection, url)
                    }
                } catch (error: IllegalArgumentException) {
                    throw IOException("Invalid address", error)
                } finally {
                    connection.disconnect()
                }
            }
            throw IOException("Too many redirects")
        }

        private fun read(connection: HttpURLConnection, url: String): ReadingPage {
            val type = connection.contentType.orEmpty()
            val mime = type.substringBefore(';').trim()
            if (mime != "text/html" && mime != "application/xhtml+xml") throw IOException("Not an HTML document")
            if (connection.contentLengthLong > MAX_BYTES) throw IOException("Page too large")
            val buffer = ByteArray(16384)
            val bytes = ByteArrayOutputStream()
            connection.inputStream.use { input ->
                while (true) {
                    val count = input.read(buffer)
                    if (count < 0) break
                    if (bytes.size() + count > MAX_BYTES) throw IOException("Page too large")
                    bytes.write(buffer, 0, count)
                }
            }
            val charset = Regex("charset\\s*=\\s*[\"']?([^;\\s\"']+)", RegexOption.IGNORE_CASE)
                .find(type)?.groupValues?.get(1)
            return bytes.toByteArray().inputStream().use { parse(it, charset, url) }
        }

        internal fun parse(input: java.io.InputStream, charset: String?, url: String): ReadingPage {
            val document = Jsoup.parse(input, charset, url)
            document.select("script, style, nav, header, footer, iframe, svg, noscript, form, [hidden]").remove()
            val main = document.selectFirst("main, article, [role=main]") ?: document.body()
            val blocks = main.select("h1, h2, h3, p, li, blockquote, pre").toList()
                .filter { it.parents().none { parent -> parent.tagName() in setOf("li", "blockquote", "pre") } }
                .map { it.wholeText().trim() }
                .filter(String::isNotBlank)
            val paragraphs = blocks.ifEmpty { listOf(main.text()).filter(String::isNotBlank) }
            return ReadingPage(document.title(), paragraphs)
        }
    }
}
