package org.openkitten.browser

import android.app.Activity
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.WindowInsets
import android.widget.LinearLayout
import android.widget.ScrollView
import java.util.concurrent.Executors

class ReaderActivity : Activity() {
    private val loader = Executors.newSingleThreadExecutor()

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val style = StudioStyle(this)
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = style.backdrop()
            setOnApplyWindowInsetsListener { view, insets ->
                if (Build.VERSION.SDK_INT >= 30) {
                    val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                    view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                }
                insets
            }
        }
        val header = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(style.dp(12), style.dp(6), style.dp(12), style.dp(6))
        }
        header.addView(style.label(getString(R.string.reader), 20f, weight = style.bold),
            LinearLayout.LayoutParams(0, -2, 1f))
        header.addView(style.button(getString(R.string.close_panel)) { finish() })
        root.addView(header)

        val article = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(style.dp(20), style.dp(14), style.dp(20), style.dp(28))
        }
        article.addView(style.label(getString(R.string.reader_loading), 16f, StudioStyle.muted))
        root.addView(ScrollView(this).apply { addView(article) }, LinearLayout.LayoutParams(-1, 0, 1f))
        setContentView(root)

        val url = intent.getStringExtra("url").orEmpty()
        loader.submit {
            val page = runCatching { ReadingPage.load(url) }.getOrNull()
            runOnUiThread {
                if (isDestroyed || isFinishing) return@runOnUiThread
                article.removeAllViews()
                if (page == null || page.paragraphs.isEmpty()) {
                    article.addView(style.label(getString(R.string.reader_error), 16f))
                } else {
                    if (page.title.isNotBlank()) article.addView(style.label(page.title, 28f, weight = style.bold))
                    // Bound the text passed to Android's layout even on unusually large pages.
                    page.paragraphs.take(300).forEach { paragraph ->
                        article.addView(style.label(paragraph.take(12000), 17f).apply {
                            setTextIsSelectable(true)
                            setLineSpacing(style.dp(4).toFloat(), 1f)
                            setPadding(0, style.dp(14), 0, 0)
                        })
                    }
                }
            }
        }
    }

    override fun onDestroy() {
        loader.shutdownNow()
        super.onDestroy()
    }
}
