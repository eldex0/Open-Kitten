package org.openkitten.browser

import org.junit.Assert.assertEquals
import org.junit.Test

class ReadingPageTest {
    @Test
    fun extractsOnlyReadableTextFromAnArticle() {
        val html = """
            <title>Carnet</title>
            <nav>Menu</nav>
            <main><h1>Bonjour</h1><p>Texte &amp; contenu.</p>
            <script>scriptText()</script><iframe src="https://example.org"></iframe>
            <p hidden>Hidden</p><blockquote><p>Une citation.</p></blockquote></main>
        """.trimIndent()

        val result = ReadingPage.parse(html.byteInputStream(), "UTF-8", "https://example.org")
        assertEquals("Carnet", result.title)
        assertEquals(listOf("Bonjour", "Texte & contenu.", "Une citation."), result.paragraphs)
    }
}
