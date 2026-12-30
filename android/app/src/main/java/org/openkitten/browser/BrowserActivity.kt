package org.openkitten.browser

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.res.ColorStateList
import android.content.Intent
import android.graphics.drawable.RippleDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.webkit.WebViewDatabase
import android.webkit.URLUtil
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.ScrollView
import android.widget.Switch
import android.widget.TextView
import android.widget.Toast
import java.io.ByteArrayInputStream

class BrowserActivity : Activity() {
    private class Tab(
        var url: String? = null,
        var title: String? = null,
        var web: WebView? = null,
        var group: String = "",
    ) {
        var sleeping = false
        var used = 0L
        var upgraded: String? = null

        @Volatile var protection = PageProtection("", "")
            private set

        @Synchronized fun trackPage(url: String?, reset: Boolean = false) {
            val address = Uri.parse(url.orEmpty())
            val host = normalizeHost(address.host)
            val page = address.buildUpon().fragment(null).apply {
                if (host.isNotEmpty() && address.path.isNullOrEmpty()) path("/")
            }.build().toString()
            if (reset || protection.page != page) protection = PageProtection(page, host)
        }

        fun snapshot() = BrowserState.Page(url.orEmpty(), title.orEmpty(), group)
    }

    private val tabs = mutableListOf<Tab>()
    private var selected = 0
    private val current get() = tabs[selected]
    private lateinit var bookmarks: Bookmarks
    private lateinit var browserState: BrowserState
    private lateinit var style: StudioStyle
    @Volatile private var shieldOn = true
    @Volatile private var siteShields = SiteShields()
    private var rules = ShieldRules.parse("")
    private val exemptHttp = mutableSetOf<String>()
    private val upgradedHosts = mutableSetOf<String>()
    private val collapsedGroups = mutableSetOf<String>()
    private var useCounter = 0L
    private lateinit var protectionReport: ProtectionReport
    private lateinit var address: EditText
    private lateinit var content: FrameLayout
    private lateinit var progress: ProgressBar
    private lateinit var back: Button
    private lateinit var forward: Button
    private lateinit var reload: Button
    private lateinit var tabButton: Button
    private lateinit var shield: ImageButton
    private lateinit var findBar: LinearLayout
    private lateinit var findField: EditText
    private lateinit var findCount: TextView
    private var findQuery = ""
    @Volatile private var defaultUserAgent: String? = null

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        bookmarks = Bookmarks(this)
        browserState = BrowserState(this)
        shieldOn = browserState.trackingProtection
        siteShields = browserState.shields
        rules = runCatching {
            assets.open(ShieldRules.BUNDLED_ASSET).bufferedReader().use { ShieldRules.parse(it.readText()) }
        }.getOrDefault(ShieldRules.parse(""))
        protectionReport = ProtectionReport(this)
        style = StudioStyle(this)
        val saved = browserState.session()
        val pages = state?.getStringArrayList("urls")?.map { BrowserState.Page(it) } ?: saved.pages
        val groups = state?.getStringArrayList("groups") ?: emptyList()
        pages.take(MAX_TABS).forEachIndexed { index, page ->
            tabs.add(
                Tab(
                    Navigation.webUrl(page.url),
                    page.title.takeIf(String::isNotBlank),
                    group = groups.getOrElse(index) { page.group },
                ),
            )
        }
        if (tabs.isEmpty()) tabs.add(Tab())
        selected = (state?.getInt("selected") ?: saved.selected).coerceIn(tabs.indices)
        setContentView(browserLayout())
        showTab(selected)
        if (state == null) openIntent(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        openIntent(intent)
    }

    private fun openIntent(intent: Intent) {
        if (intent.action != Intent.ACTION_VIEW) return
        val url = intent.dataString?.let(Navigation::webUrl) ?: return
        if (browserState.externalLinksInNewTab && current.url != null && tabs.size < MAX_TABS) addTab()
        open(url)
    }

    private fun browserLayout(): View {
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = style.backdrop()
            isFocusableInTouchMode = true
            setOnApplyWindowInsetsListener { view, insets ->
                if (Build.VERSION.SDK_INT >= 30) {
                    val edges = insets.getInsets(
                        WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout(),
                    )
                    val keyboard = insets.getInsets(WindowInsets.Type.ime())
                    view.setPadding(edges.left, edges.top, edges.right, maxOf(edges.bottom, keyboard.bottom))
                }
                insets
            }
        }
        // Safari layout: the page fills the screen; the controls float at the bottom.
        content = FrameLayout(this).apply { isFocusableInTouchMode = true }
        root.addView(content, LinearLayout.LayoutParams(-1, 0, 1f))

        progress = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progressTintList = ColorStateList.valueOf(StudioStyle.accent)
        }
        root.addView(progress, LinearLayout.LayoutParams(-1, dp(2)))

        findBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = style.panel(StudioStyle.bar, 22)
            setPadding(dp(12), 0, dp(4), 0)
            visibility = View.GONE
        }
        findField = EditText(this).apply {
            setSingleLine()
            inputType = InputType.TYPE_CLASS_TEXT
            imeOptions = EditorInfo.IME_ACTION_SEARCH or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            setHint(R.string.find_hint)
            setHintTextColor(StudioStyle.muted)
            setTextColor(StudioStyle.text)
            typeface = style.regular
            textSize = 15f
            setPadding(0, 0, 0, 0)
            background = null
            addTextChangedListener(object : TextWatcher {
                override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) = Unit
                override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) = Unit
                override fun afterTextChanged(s: Editable?) = findInPage(s?.toString().orEmpty())
            })
            setOnEditorActionListener { _, action, event ->
                val enter = event?.keyCode == KeyEvent.KEYCODE_ENTER && event.action == KeyEvent.ACTION_DOWN
                if (enter || action == EditorInfo.IME_ACTION_SEARCH) {
                    findNext(true)
                    true
                } else {
                    false
                }
            }
        }
        findBar.addView(findField, LinearLayout.LayoutParams(0, dp(44), 1f))
        findCount = style.label("", 12f, StudioStyle.muted).apply { setPadding(dp(4), 0, dp(4), 0) }
        findBar.addView(findCount, LinearLayout.LayoutParams(-2, -2))
        findBar.addView(control("‹", R.string.find_previous) { findNext(false) }, LinearLayout.LayoutParams(dp(36), dp(40)))
        findBar.addView(control("›", R.string.find_next) { findNext(true) }, LinearLayout.LayoutParams(dp(36), dp(40)))
        findBar.addView(control("×", R.string.close_panel, ::closeFind), LinearLayout.LayoutParams(dp(36), dp(40)))
        root.addView(
            findBar,
            LinearLayout.LayoutParams(-1, dp(48)).apply {
                leftMargin = dp(14)
                rightMargin = dp(14)
                bottomMargin = dp(4)
            },
        )

        val dock = FrameLayout(this).apply { setPadding(dp(8), dp(2), dp(8), dp(8)) }
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(6), dp(6), dp(6), dp(4))
            background = style.panel(StudioStyle.bar, 26)
        }
        val pill = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = style.panel(StudioStyle.urlField, 22)
            setPadding(dp(4), 0, dp(4), 0)
        }
        shield = ImageButton(this).apply {
            setImageResource(R.drawable.ic_cat_shield)
            contentDescription = getString(R.string.privacy_report)
            tooltipText = getString(R.string.shields)
            background = RippleDrawable(ColorStateList.valueOf(0x33C6B0FF), null, null)
            setPadding(dp(10), dp(10), dp(10), dp(10))
            setOnClickListener { showShields() }
        }
        pill.addView(shield, LinearLayout.LayoutParams(dp(40), dp(40)))
        address = EditText(this).apply {
            setSingleLine()
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
            imeOptions = EditorInfo.IME_ACTION_GO or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            setHint(R.string.address)
            setHintTextColor(StudioStyle.muted)
            setTextColor(StudioStyle.text)
            typeface = style.regular
            textSize = 15f
            gravity = Gravity.CENTER
            setSelectAllOnFocus(true)
            setPadding(0, 0, 0, 0)
            background = null
            // Open the keyboard after the finger lifts, so the rising dock does not steal the tap.
            showSoftInputOnFocus = false
            setOnTouchListener { view, event ->
                if (event.action == MotionEvent.ACTION_UP) {
                    view.postDelayed({
                        if (view.hasFocus()) {
                            view.context.getSystemService(InputMethodManager::class.java)
                                .showSoftInput(view, InputMethodManager.SHOW_IMPLICIT)
                        }
                    }, 50)
                }
                false
            }
            setOnEditorActionListener { _, action, event ->
                val enter = event?.keyCode == KeyEvent.KEYCODE_ENTER
                if (enter && event.action != KeyEvent.ACTION_DOWN) return@setOnEditorActionListener true
                if (!enter && action != EditorInfo.IME_ACTION_GO) return@setOnEditorActionListener false
                val destination = Navigation.destination(
                    text.toString(),
                    removeTracking = false,
                    searchEngine = Navigation.SearchEngine.from(browserState.searchEngine),
                )
                if (destination == null) {
                    if (text.isNotBlank()) message(R.string.invalid_address)
                } else {
                    getSystemService(InputMethodManager::class.java)
                        .hideSoftInputFromWindow(windowToken, 0)
                    content.requestFocus()
                    open(destination)
                }
                true
            }
        }
        pill.addView(address, LinearLayout.LayoutParams(0, dp(44), 1f))
        reload = control("↻", R.string.reload) {
            if (current.web == null) current.url?.let(::open) else reloadPage()
        }
        pill.addView(reload, LinearLayout.LayoutParams(dp(40), dp(40)))
        pill.addView(control("⋯", R.string.browser_menu, ::showMenu), LinearLayout.LayoutParams(dp(40), dp(40)))
        bar.addView(pill, LinearLayout.LayoutParams(-1, dp(44)))

        val nav = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(2), dp(2), dp(2), 0)
        }
        back = control("‹", R.string.back) { current.web?.takeIf(WebView::canGoBack)?.goBack() }
        forward = control("›", R.string.forward) { current.web?.takeIf(WebView::canGoForward)?.goForward() }
        val share = control("⤴", R.string.share_page, ::sharePage)
        val library = control("▤", R.string.bookmarks, ::showBookmarks)
        tabButton = control("❐", R.string.tabs, ::showTabs)
        listOf(back, forward, share, library, tabButton).forEach {
            nav.addView(it, LinearLayout.LayoutParams(0, dp(44), 1f))
        }
        bar.addView(nav, LinearLayout.LayoutParams(-1, dp(44)))
        dock.addView(bar, FrameLayout.LayoutParams(-1, -2))
        root.addView(dock)
        return root
    }

    private fun control(symbol: String, label: Int, action: () -> Unit): Button =
        style.icon(symbol, action).apply {
            contentDescription = getString(label)
        }

    /** Safari-style start page: a Favorites grid over the blurred backdrop. */
    private fun home(): View {
        val page = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), dp(28), dp(20), dp(24))
        }
        page.addView(style.label(getString(R.string.bookmarks), 30f, weight = style.bold).apply {
            setPadding(dp(2), 0, 0, dp(16))
        })
        val entries = bookmarks.all()
        if (entries.isEmpty()) {
            page.addView(style.label(getString(R.string.no_bookmarks), 15f, StudioStyle.muted))
        } else {
            entries.chunked(FAVORITE_COLUMNS).forEach { row ->
                val line = LinearLayout(this).apply {
                    orientation = LinearLayout.HORIZONTAL
                    setPadding(0, dp(4), 0, dp(8))
                }
                row.forEach { (url, title) ->
                    line.addView(favoriteTile(url, title), LinearLayout.LayoutParams(0, -2, 1f))
                }
                repeat(FAVORITE_COLUMNS - row.size) {
                    line.addView(View(this), LinearLayout.LayoutParams(0, -2, 1f))
                }
                page.addView(line, LinearLayout.LayoutParams(-1, -2))
            }
        }
        page.addView(style.button(getString(R.string.history)) { showHistory() },
            LinearLayout.LayoutParams(-1, dp(48)).apply { topMargin = dp(16) })
        return ScrollView(this).apply {
            isFillViewport = true
            addView(page, FrameLayout.LayoutParams(-1, -2))
        }
    }

    private fun favoriteTile(url: String, title: String): View {
        val host = Uri.parse(url).host?.removePrefix("www.").orEmpty()
        val letter = (host.firstOrNull() ?: title.firstOrNull() ?: '?').uppercaseChar().toString()
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            isClickable = true
            background = RippleDrawable(ColorStateList.valueOf(0x33C6B0FF), null, null)
            setOnClickListener { open(url) }
            addView(style.label(letter, 24f, StudioStyle.accent, style.semibold).apply {
                gravity = Gravity.CENTER
                background = style.panel(StudioStyle.surface, 16)
            }, LinearLayout.LayoutParams(dp(60), dp(60)))
            addView(style.label(host.ifEmpty { title }, 11f, StudioStyle.muted).apply {
                gravity = Gravity.CENTER
                maxLines = 1
                ellipsize = android.text.TextUtils.TruncateAt.END
            }, LinearLayout.LayoutParams(-1, -2).apply { topMargin = dp(6) })
        }
    }

    private fun showTab(index: Int) {
        if (findBar.visibility == View.VISIBLE) closeFind()
        tabs.getOrNull(selected)?.web?.onPause()
        selected = index
        content.requestFocus()
        val tab = current
        tab.used = ++useCounter
        val web = tab.web ?: tab.url?.let {
            val destination = cleanUrl(upgradeForLoad(it))
            tab.url = destination
            tab.trackPage(destination)
            tab.sleeping = false
            createWeb(tab).apply {
                applySite(tab, destination)
                loadUrl(destination)
            }
        }
        mount(web ?: home())
        web?.onResume()
        sleepExtraTabs()
        address.setText(tab.url.orEmpty())
        updateControls()
        saveSession()
    }

    private fun open(url: String) {
        if (findBar.visibility == View.VISIBLE) closeFind()
        val tab = current
        val loaded = upgradeForLoad(url)
        val destination = cleanUrl(loaded)
        tab.upgraded = loaded.takeIf { it != url }
        tab.url = destination
        tab.title = null
        tab.sleeping = false
        tab.used = ++useCounter
        tab.trackPage(destination, reset = true)
        val web = tab.web ?: createWeb(tab).also { mount(it) }
        applySite(tab, destination)
        address.setText(destination)
        web.loadUrl(destination)
        updateControls()
        saveSession()
    }

    private fun mount(view: View) {
        content.removeAllViews()
        content.addView(view, FrameLayout.LayoutParams(-1, -1))
    }

    // Websites need JavaScript. No JavaScript bridge exposes native application methods.
    @SuppressLint("SetJavaScriptEnabled")
    private fun createWeb(tab: Tab): WebView = WebView(this).apply {
        tab.web = this
        settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            javaScriptCanOpenWindowsAutomatically = false
            setSupportMultipleWindows(false)
            safeBrowsingEnabled = true
            mediaPlaybackRequiresUserGesture = true
            setGeolocationEnabled(false)
        }
        if (defaultUserAgent == null) defaultUserAgent = settings.userAgentString
        setFindListener { active, total, done ->
            if (done && tab === current) showFindResult(active, total)
        }
        CookieManager.getInstance().setAcceptThirdPartyCookies(this, false)
        webViewClient = object : WebViewClient() {
            override fun onPageStarted(view: WebView, url: String, favicon: android.graphics.Bitmap?) {
                tab.trackPage(url)
                applySite(tab, url)
                if (tab === current) updateControls()
            }

            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                if (!request.isForMainFrame) return false
                val requested = request.url.toString()
                if (Navigation.webUrl(requested) == null) return true
                if (request.method != "GET") return false
                // A page pushed back to HTTP would loop with HTTPS-Only: refuse it.
                val candidate = Navigation.upgradeToHttps(requested)
                val tried = candidate != null &&
                    (candidate == view.url || candidate == tab.upgraded || cleanUrl(candidate) == tab.upgraded)
                if (browserState.httpsOnly && tried) return true
                val destination = cleanUrl(upgradeForLoad(requested))
                if (destination == requested) {
                    applySite(tab, destination)
                    return false
                }
                tab.upgraded = destination
                tab.trackPage(destination, reset = true)
                applySite(tab, destination)
                view.loadUrl(destination)
                return true
            }

            override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
                Navigation.webUrl(url)?.let { tab.url = it }
                if (tab === current) {
                    if (!address.hasFocus()) address.setText(tab.url.orEmpty())
                    updateControls()
                }
                saveSession()
            }

            override fun onPageFinished(view: WebView, url: String) {
                val finalUrl = Navigation.webUrl(url) ?: return
                if (view.url != finalUrl) return
                val title = view.title?.takeIf(String::isNotBlank) ?: finalUrl
                tab.title = title
                browserState.record(finalUrl, title)
                SiteShields.hostOf(finalUrl)?.let(upgradedHosts::remove)
                tab.upgraded = null
                if (shieldsFor(finalUrl)) injectCosmetic(view, finalUrl)
                saveSession()
            }

            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                val requested = request.url.toString()
                if (request.isForMainFrame) {
                    // This callback can arrive before onPageStarted. Both use the same tally.
                    tab.trackPage(requested)
                    return null
                }
                val page = tab.protection
                if (!shieldsFor(page.page)) return null
                if (!rules.blocks(requested, page.page, ShieldRules.resourceKind(requested))) return null
                val label = Navigation.trackerDomain(request.url.host) ?: request.url.host ?: return null
                page.record(label)
                protectionReport.record(label)
                return WebResourceResponse("text/plain", "UTF-8", ByteArrayInputStream(byteArrayOf()))
            }

            override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                if (!request.isForMainFrame || tab !== current) return
                val url = request.url.toString()
                if (!browserState.httpsOnly || !url.startsWith("https://", ignoreCase = true)) return
                val host = SiteShields.hostOf(url) ?: return
                if (!upgradedHosts.remove(host)) return
                tab.upgraded = null
                offerHttpFallback(url, host)
            }

            override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                releaseWeb(tab)
                if (tab === current) {
                    mount(home())
                    updateControls()
                    message(R.string.renderer_error)
                }
                return true
            }
        }
        webChromeClient = object : WebChromeClient() {
            override fun onReceivedTitle(view: WebView, title: String) { tab.title = title }

            override fun onProgressChanged(view: WebView, newProgress: Int) {
                if (tab === current) updateControls()
            }
        }
        setDownloadListener { url, _, disposition, mime, _ ->
            Navigation.webUrl(url)?.let { download -> confirmDownload(download, disposition, mime) }
        }
    }

    private fun updateControls() {
        val web = current.web
        val url = current.url
        val percent = web?.progress ?: 100
        progress.progress = percent
        progress.visibility = if (percent < 100) View.VISIBLE else View.INVISIBLE
        back.isEnabled = web?.canGoBack() == true
        forward.isEnabled = web?.canGoForward() == true
        reload.isEnabled = url != null
        shield.imageAlpha = if (shieldsFor(current.url)) 255 else 120
        tabButton.contentDescription = resources.getQuantityString(R.plurals.tab_count, tabs.size, tabs.size)
    }

    private fun showTabs(): Unit = style.dialog(getString(R.string.tabs)) { rows, dialog ->
        style.addRow(rows, style.button(getString(R.string.new_tab), primary = true) {
            dialog.dismiss()
            addTab()
        })
        var drawnGroup = ""
        var index = 0
        while (index < tabs.size) {
            val group = tabs[index].group
            if (group != drawnGroup) {
                drawnGroup = group
                if (group.isNotEmpty()) style.addRow(rows, groupChip(group, dialog))
            }
            val members = (index until tabs.size).takeWhile { tabs[it].group == group }
            val collapsed = group.isNotEmpty() && group in collapsedGroups
            addTabRows(rows, members.filter { !collapsed || it == selected }, dialog)
            index += members.size
        }
        style.addRow(rows, style.button(getString(R.string.tab_settings)) {
            dialog.dismiss()
            showTabSettings()
        })
        style.addRow(rows, style.button(getString(R.string.recent_tabs)) {
            dialog.dismiss()
            showRecentTabs()
        })
    }.show()

    private fun addTabRows(rows: LinearLayout, indices: List<Int>, dialog: android.app.Dialog) {
        if (indices.isEmpty()) return
        if (browserState.tabGrid) {
            indices.chunked(2).forEach { pair ->
                val row = LinearLayout(this)
                pair.forEach { index ->
                    row.addView(tabTile(index, dialog), LinearLayout.LayoutParams(0, -2, 1f).apply {
                        if (index != pair.first()) leftMargin = dp(6)
                    })
                }
                if (pair.size == 1) row.addView(View(this), LinearLayout.LayoutParams(0, 0, 1f))
                style.addRow(rows, row)
            }
        } else {
            indices.forEach { index -> style.addRow(rows, tabTile(index, dialog)) }
        }
    }

    private fun groupChip(group: String, dialog: android.app.Dialog): View {
        val collapsed = group in collapsedGroups
        return style.button("${if (collapsed) "▸" else "▾"} ${groupLabel(group)}") {
            if (!collapsedGroups.remove(group)) collapsedGroups += group
            dialog.dismiss()
            showTabs()
        }.apply { setTextColor(groupColor(group)) }
    }

    private fun groupLabel(group: String): String = when (group) {
        "blue" -> getString(R.string.group_blue)
        "orange" -> getString(R.string.group_orange)
        "green" -> getString(R.string.group_green)
        "purple" -> getString(R.string.group_purple)
        "pink" -> getString(R.string.group_pink)
        else -> group
    }

    private fun groupColor(group: String): Int = when (group) {
        "blue" -> 0xFF8FBBFF.toInt()
        "orange" -> 0xFFFFC08A.toInt()
        "green" -> 0xFFA4FFDC.toInt()
        "purple" -> 0xFFC6B0FF.toInt()
        "pink" -> 0xFFFFA6D4.toInt()
        else -> StudioStyle.accent
    }

    private fun showTabMenu(index: Int) {
        val tab = tabs.getOrNull(index) ?: return
        val actions = mutableListOf<String>()
        actions.addAll(groupIds.map(::groupLabel))
        val hasGroup = tab.group.isNotEmpty()
        if (hasGroup) actions.add(getString(R.string.remove_from_group))
        val canSleep = index != selected && tab.web != null
        if (canSleep) actions.add(getString(R.string.put_tab_sleep))
        AlertDialog.Builder(this).setTitle(R.string.tab_group)
            .setItems(actions.toTypedArray()) { _, which ->
                when {
                    which < groupIds.size -> setTabGroup(index, groupIds[which])
                    hasGroup && which == groupIds.size -> setTabGroup(index, "")
                    canSleep -> {
                        sleepTab(index)
                        showTabs()
                    }
                }
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private fun setTabGroup(index: Int, group: String) {
        val tab = tabs.getOrNull(index) ?: return
        tab.group = if (group in groupIds) group else ""
        saveSession()
        showTabs()
    }

    private fun tabTile(index: Int, dialog: android.app.Dialog): LinearLayout {
        val tab = tabs[index]
        val title = tab.title ?: tab.url ?: getString(R.string.new_tab)
        val host = tab.url?.let { Uri.parse(it).host }
        val detail = if (tab.sleeping && host != null) "$host · ${getString(R.string.tab_sleeping)}" else host
        return LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = RippleDrawable(
                ColorStateList.valueOf(0x33C6B0FF),
                style.panel(if (index == selected) StudioStyle.selection else StudioStyle.surface, 18),
                null,
            )
            setPadding(dp(10), dp(8), dp(10), dp(10))
            minimumHeight = dp(112)
            isClickable = true
            setOnClickListener {
                dialog.dismiss()
                showTab(index)
            }
            setOnLongClickListener {
                dialog.dismiss()
                showTabMenu(index)
                true
            }
            val header = LinearLayout(this@BrowserActivity).apply { gravity = Gravity.CENTER_VERTICAL }
            header.addView(style.label(title, 13f, if (index == selected) StudioStyle.accent else StudioStyle.text, style.semibold).apply {
                maxLines = 2
                ellipsize = android.text.TextUtils.TruncateAt.END
            }, LinearLayout.LayoutParams(0, -2, 1f))
            header.addView(control("×", R.string.close_tab) {
                dialog.dismiss()
                closeTab(index)
                showTabs()
            }.apply {
                contentDescription = getString(R.string.close_named_tab, title)
            }, LinearLayout.LayoutParams(dp(36), dp(36)))
            addView(header, LinearLayout.LayoutParams(-1, -2))
            if (!detail.isNullOrBlank()) {
                addView(style.label(detail, 11f, StudioStyle.muted).apply {
                    maxLines = 1
                    ellipsize = android.text.TextUtils.TruncateAt.END
                }, LinearLayout.LayoutParams(-1, -2))
            }
        }
    }

    private fun showTabSettings(): Unit = style.dialog(getString(R.string.tab_settings)) { rows, dialog ->
        style.addRow(rows, setting(R.string.tabs_grid, browserState.tabGrid) { browserState.tabGrid = it })
        style.addRow(rows, setting(R.string.tabs_restore, browserState.restoreTabs) {
            browserState.restoreTabs = it
            saveSession()
        })
        style.addRow(rows, setting(R.string.tabs_external, browserState.externalLinksInNewTab) {
            browserState.externalLinksInNewTab = it
        })
        style.addRow(rows, style.button(getString(R.string.tab_duplicate)) {
            val url = current.url
            val group = current.group
            dialog.dismiss()
            addTab(url, group)
        }.apply { isEnabled = current.url != null && tabs.size < MAX_TABS })
        style.addRow(rows, style.button(getString(R.string.tabs_close_all)) {
            dialog.dismiss()
            AlertDialog.Builder(this).setMessage(R.string.tabs_close_all_question)
                .setNegativeButton(android.R.string.cancel, null)
                .setPositiveButton(R.string.tabs_close_all) { _, _ -> closeAllTabs() }.show()
        })
        style.addRow(rows, style.button(getString(R.string.tabs)) {
            dialog.dismiss()
            showTabs()
        })
    }.show()

    private fun setting(label: Int, checked: Boolean, change: (Boolean) -> Unit): Switch =
        Switch(this).apply {
            text = getString(label)
            typeface = style.regular
            setTextColor(StudioStyle.text)
            thumbTintList = ColorStateList(
                arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf()),
                intArrayOf(StudioStyle.mint, StudioStyle.muted),
            )
            minimumHeight = dp(52)
            background = style.panel(StudioStyle.canvas, 12)
            setPadding(dp(12), dp(6), dp(12), dp(6))
            isChecked = checked
            setOnCheckedChangeListener { _, value -> change(value) }
        }

    private fun showRecentTabs(): Unit = style.dialog(getString(R.string.recent_tabs)) { rows, dialog ->
        val recent = browserState.closedTabs()
        if (recent.isEmpty()) style.addRow(rows, style.label(getString(R.string.no_recent_tabs), 15f, StudioStyle.muted))
        recent.forEachIndexed { index, page ->
            style.addRow(rows, style.row(page.title.ifBlank { page.url }, Uri.parse(page.url).host, false) {
                if (tabs.size == MAX_TABS) {
                    message(R.string.tab_limit)
                } else {
                    dialog.dismiss()
                    browserState.removeClosed(index)
                    addTab(page.url, page.group)
                }
            })
        }
    }.show()

    private fun addTab(url: String? = null, group: String = "") {
        if (tabs.size == MAX_TABS) {
            message(R.string.tab_limit)
            return
        }
        tabs.add(Tab(group = group))
        showTab(tabs.lastIndex)
        if (url != null) open(url)
    }

    private fun closeTab(index: Int) {
        val closing = tabs[index]
        browserState.rememberClosed(listOf(closing.snapshot()))
        if (index != selected) {
            tabs.removeAt(index).web?.destroy()
            if (index < selected) selected--
            updateControls()
            saveSession()
            return
        }
        content.removeAllViews()
        tabs.removeAt(index).web?.destroy()
        if (tabs.isEmpty()) tabs.add(Tab())
        selected = -1
        showTab(index.coerceAtMost(tabs.lastIndex))
    }

    private fun closeAllTabs() {
        browserState.rememberClosed(tabs.asReversed().map(Tab::snapshot))
        content.removeAllViews()
        tabs.forEach { it.web?.destroy() }
        tabs.clear()
        tabs.add(Tab())
        selected = -1
        showTab(0)
    }

    private fun toggleBookmark() {
        val url = current.url ?: return
        val added = bookmarks.toggle(url, current.title ?: url)
        updateControls()
        message(if (added) R.string.bookmark_added else R.string.bookmark_removed)
    }

    private fun showBookmarks() = style.dialog(getString(R.string.bookmarks)) { rows, dialog ->
        val pages = bookmarks.all().map { BrowserState.Page(it.first, it.second) }
        showPages(rows, pages, R.string.no_bookmarks) { url ->
            dialog.dismiss()
            open(url)
        }
    }.show()

    private fun showHistory(): Unit = style.dialog(getString(R.string.history)) { rows, dialog ->
        val pages = browserState.history()
        if (pages.isNotEmpty()) style.addRow(rows, style.button(getString(R.string.clear_history)) {
            dialog.dismiss()
            AlertDialog.Builder(this).setMessage(R.string.clear_history_question)
                .setNegativeButton(android.R.string.cancel, null)
                .setPositiveButton(R.string.clear_history) { _, _ ->
                    browserState.clearHistory()
                    showHistory()
                }.show()
        })
        showPages(rows, pages, R.string.no_history) { url ->
            dialog.dismiss()
            open(url)
        }
    }.show()

    private fun showPages(rows: LinearLayout, pages: List<BrowserState.Page>, empty: Int, choose: (String) -> Unit) {
        if (pages.isEmpty()) style.addRow(rows, style.label(getString(empty), 15f, StudioStyle.muted))
        pages.forEach { page ->
            val url = Navigation.webUrl(page.url) ?: return@forEach
            style.addRow(rows, style.row(page.title.ifBlank { url }, Uri.parse(url).host, false) {
                choose(url)
            })
        }
    }

    private fun showShields() {
        val page = current.protection
        val site = page.host
        protectionReport.save()
        style.dialog(getString(R.string.privacy_report)) { rows, dialog ->
            if (site.isNotEmpty()) {
                protectionSection(rows, site, page.domains())
                val siteEnabled = siteShields.isEnabled(site)
                style.addRow(rows, setting(R.string.shield_on_site, siteEnabled) { enabled ->
                    if (enabled == siteEnabled) return@setting
                    changeShields { it.toggle(site) }
                    dialog.dismiss()
                    reloadPage()
                }.apply { isEnabled = shieldOn })
                val scriptsBlocked = siteShields.scriptsBlocked(site)
                style.addRow(rows, setting(R.string.shield_block_scripts, scriptsBlocked) { blocked ->
                    if (blocked == scriptsBlocked) return@setting
                    changeShields { it.toggleScripts(site) }
                    dialog.dismiss()
                    reloadPage()
                }.apply { isEnabled = shieldOn && siteEnabled })
            }
            protectionSection(rows, getString(R.string.shield_last_30_days), protectionReport.recentDomains())
            style.addRow(rows, setting(R.string.shield_all_sites, shieldOn) { enabled ->
                if (enabled == shieldOn) return@setting
                shieldOn = enabled
                browserState.trackingProtection = enabled
                dialog.dismiss()
                updateControls()
                reloadPage()
            })
            style.addRow(rows, style.label(getString(R.string.shield_details), 13f, StudioStyle.muted))
        }.show()
    }

    private fun protectionSection(rows: LinearLayout, heading: String, totals: Map<String, Int>) {
        style.addRow(rows, style.label(heading, 16f, weight = style.bold))
        val count = totals.values.sum()
        style.addRow(rows, style.label(
            resources.getQuantityString(R.plurals.blocked_requests, count, count), 15f, StudioStyle.mint,
        ))
        totals.entries.sortedByDescending { it.value }.forEach { (domain, hits) ->
            val value = getString(R.string.shield_domain_count, domain, hits)
            style.addRow(rows, style.label(value, 14f, StudioStyle.muted))
        }
    }

    private fun showMenu() = style.dialog(getString(R.string.browser_menu)) { rows, dialog ->
        fun item(label: Int, enabled: Boolean = true, action: () -> Unit) {
            style.addRow(rows, style.button(getString(label)) {
                dialog.dismiss()
                action()
            }.apply { isEnabled = enabled })
        }
        style.addRow(rows, setting(R.string.https_only, browserState.httpsOnly) { enabled ->
            browserState.httpsOnly = enabled
        })
        val currentUrl = current.url
        val saved = currentUrl != null && bookmarks.contains(currentUrl)
        style.addRow(rows, style.button(getString(if (saved) R.string.remove_bookmark else R.string.add_bookmark)) {
            dialog.dismiss()
            toggleBookmark()
        }.apply { isEnabled = currentUrl != null })
        if (currentUrl != null && SiteShields.hostOf(currentUrl) != null) {
            style.addRow(rows, setting(R.string.desktop_site, browserState.desktopFor(currentUrl)) { enabled ->
                browserState.setDesktopFor(currentUrl, enabled)
                dialog.dismiss()
                applySite(current, currentUrl)
                reloadPage()
            })
            style.addRow(rows, zoomRow(currentUrl))
            item(R.string.find_in_page) { openFind() }
        }
        item(R.string.new_tab) { addTab() }
        item(R.string.tab_settings, action = ::showTabSettings)
        item(R.string.history, action = ::showHistory)
        item(R.string.bookmarks, action = ::showBookmarks)
        item(R.string.reader, current.url != null) {
            startActivity(Intent(this, ReaderActivity::class.java).putExtra("url", current.url?.let(::cleanUrl)))
        }
        item(R.string.share_page, current.url != null) { sharePage() }
        item(R.string.downloads) {
            try {
                startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS))
            } catch (_: ActivityNotFoundException) {
                message(R.string.download_failed)
            }
        }
        item(R.string.settings, action = ::showSettings)
    }.show()

    private fun showSettings(): Unit = style.dialog(getString(R.string.settings)) { rows, dialog ->
        style.addRow(rows, style.label(getString(R.string.section_navigation), 13f, StudioStyle.muted))
        style.addRow(rows, setting(R.string.https_only, browserState.httpsOnly) { browserState.httpsOnly = it })
        style.addRow(rows, style.row(
            getString(R.string.search_engine),
            engineLabel(browserState.searchEngine),
            false,
        ) { showSearchEngine() })
        style.addRow(rows, style.label(getString(R.string.section_privacy), 13f, StudioStyle.muted))
        style.addRow(rows, setting(R.string.shield_all_sites, shieldOn) { enabled ->
            if (enabled == shieldOn) return@setting
            shieldOn = enabled
            browserState.trackingProtection = enabled
            updateControls()
            reloadPage()
        })
        style.addRow(rows, style.button(getString(R.string.clear_data)) { clearBrowsingData() })
        style.addRow(rows, style.label(getString(R.string.section_tabs), 13f, StudioStyle.muted))
        style.addRow(rows, style.button(getString(R.string.tab_settings)) {
            dialog.dismiss()
            showTabSettings()
        })
        style.addRow(rows, style.label(getString(R.string.section_about), 13f, StudioStyle.muted))
        val version = try {
            packageManager.getPackageInfo(packageName, 0).versionName.orEmpty()
        } catch (_: Exception) {
            ""
        }
        style.addRow(rows, style.label(getString(R.string.about_version, version), 14f, StudioStyle.muted))
        WebView.getCurrentWebViewPackage()?.versionName?.let {
            style.addRow(rows, style.label(getString(R.string.about_webview, it), 14f, StudioStyle.muted))
        }
    }.show()

    private fun engineLabel(id: String): String = when (Navigation.SearchEngine.from(id)) {
        Navigation.SearchEngine.DUCKDUCKGO -> getString(R.string.engine_duckduckgo)
        Navigation.SearchEngine.GOOGLE -> getString(R.string.engine_google)
        Navigation.SearchEngine.BING -> getString(R.string.engine_bing)
        Navigation.SearchEngine.ECOSIA -> getString(R.string.engine_ecosia)
    }

    private fun showSearchEngine() {
        val engines = Navigation.SearchEngine.entries
        val labels = engines.map { engineLabel(it.id) }.toTypedArray()
        val current = engines.indexOf(Navigation.SearchEngine.from(browserState.searchEngine))
        AlertDialog.Builder(this)
            .setTitle(R.string.search_engine)
            .setSingleChoiceItems(labels, current) { dialog, which ->
                browserState.searchEngine = engines[which].id
                dialog.dismiss()
            }
            .setNegativeButton(android.R.string.cancel, null)
            .show()
    }

    private fun clearBrowsingData() {
        AlertDialog.Builder(this)
            .setTitle(R.string.clear_data)
            .setMessage(R.string.clear_data_question)
            .setNegativeButton(android.R.string.cancel, null)
            .setPositiveButton(R.string.clear_data) { _, _ ->
                CookieManager.getInstance().removeAllCookies(null)
                CookieManager.getInstance().flush()
                WebStorage.getInstance().deleteAllData()
                val database = WebViewDatabase.getInstance(this)
                database.clearFormData()
                database.clearHttpAuthUsernamePassword()
                tabs.forEach { it.web?.clearCache(true) }
                browserState.clearHistory()
                message(R.string.clear_data_done)
            }
            .show()
    }

    private fun confirmDownload(url: String, disposition: String?, mime: String?) {
        val name = Navigation.safeDownloadName(URLUtil.guessFileName(url, disposition, mime))
        AlertDialog.Builder(this).setTitle(R.string.downloads)
            .setMessage(getString(R.string.download_question, name, Uri.parse(url).host))
            .setNegativeButton(android.R.string.cancel, null)
            .setPositiveButton(R.string.download_save) { _, _ ->
                try {
                    val manager = getSystemService(DownloadManager::class.java)
                    val request = DownloadManager.Request(Uri.parse(url)).setTitle(name)
                        .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                    if (Build.VERSION.SDK_INT >= 29) {
                        request.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name)
                    } else {
                        request.setDestinationInExternalFilesDir(this, Environment.DIRECTORY_DOWNLOADS, name)
                    }
                    manager.enqueue(request)
                    message(R.string.download_started)
                } catch (_: RuntimeException) {
                    message(R.string.download_failed)
                }
            }.show()
    }

    private fun sharePage() {
        val url = current.url ?: return
        startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, cleanUrl(url))
        }, getString(R.string.share_page)))
    }

    private fun openFind() {
        findBar.visibility = View.VISIBLE
        findField.requestFocus()
        findField.selectAll()
        getSystemService(InputMethodManager::class.java).showSoftInput(findField, InputMethodManager.SHOW_IMPLICIT)
    }

    private fun closeFind() {
        findBar.visibility = View.GONE
        findField.setText("")
        findQuery = ""
        findCount.text = ""
        current.web?.clearMatches()
        getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(findField.windowToken, 0)
        content.requestFocus()
    }

    private fun findInPage(query: String) {
        findQuery = query
        val web = current.web ?: return
        if (query.isEmpty()) {
            web.clearMatches()
            findCount.text = ""
            return
        }
        web.findAllAsync(query)
    }

    private fun findNext(forward: Boolean) {
        val web = current.web ?: return
        if (findBar.visibility != View.VISIBLE || findQuery.isEmpty()) return
        web.findNext(forward)
    }

    private fun showFindResult(active: Int, total: Int) {
        findCount.text = when {
            findQuery.isEmpty() -> ""
            total == 0 -> getString(R.string.find_none)
            else -> getString(R.string.find_count, (active + 1).coerceIn(1, total), total)
        }
    }

    /** Row with −, percent and + buttons for the site's text zoom. */
    private fun zoomRow(url: String): View {
        val row = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            background = style.panel(StudioStyle.canvas, 12)
            setPadding(dp(10), dp(2), dp(4), dp(2))
            minimumHeight = dp(52)
        }
        row.addView(
            style.label(getString(R.string.page_zoom), 15f, StudioStyle.text),
            LinearLayout.LayoutParams(0, -2, 1f),
        )
        var zoom = browserState.zoomFor(url)
        val value = style.label("", 14f, StudioStyle.muted, style.semibold).apply { gravity = Gravity.CENTER }
        var minus: Button? = null
        var plus: Button? = null
        fun refresh() {
            value.text = getString(R.string.zoom_value, zoom)
            minus?.isEnabled = zoom > BrowserState.MIN_ZOOM
            plus?.isEnabled = zoom < BrowserState.MAX_ZOOM
            current.web?.settings?.textZoom = zoom
        }
        minus = control("−", R.string.zoom_out) {
            zoom = (zoom - BrowserState.ZOOM_STEP).coerceIn(BrowserState.MIN_ZOOM, BrowserState.MAX_ZOOM)
            browserState.setZoomFor(url, zoom)
            refresh()
        }
        plus = control("+", R.string.zoom_in) {
            zoom = (zoom + BrowserState.ZOOM_STEP).coerceIn(BrowserState.MIN_ZOOM, BrowserState.MAX_ZOOM)
            browserState.setZoomFor(url, zoom)
            refresh()
        }
        row.addView(minus, LinearLayout.LayoutParams(dp(40), dp(44)))
        row.addView(value, LinearLayout.LayoutParams(dp(56), -2))
        row.addView(plus, LinearLayout.LayoutParams(dp(40), dp(44)))
        refresh()
        return row
    }

    private fun cleanUrl(url: String) = if (shieldsFor(url)) Navigation.clean(url) else url

    private fun shieldsFor(url: String?): Boolean = shieldOn && siteShields.enabledFor(url.orEmpty())

    private fun scriptsBlockedFor(url: String?): Boolean = shieldOn && siteShields.scriptsBlockedFor(url.orEmpty())

    /** Applies per-site settings to the tab's renderer: scripts, desktop site and zoom. */
    private fun applySite(tab: Tab, url: String) {
        val web = tab.web ?: return
        val enabled = !scriptsBlockedFor(url)
        if (web.settings.javaScriptEnabled != enabled) web.settings.javaScriptEnabled = enabled
        val userAgent = if (browserState.desktopFor(url)) {
            Navigation.desktopUserAgent(defaultUserAgent.orEmpty())
        } else {
            defaultUserAgent
        }
        if (userAgent != null && web.settings.userAgentString != userAgent) web.settings.userAgentString = userAgent
        val zoom = browserState.zoomFor(url)
        if (web.settings.textZoom != zoom) web.settings.textZoom = zoom
    }

    /** Injects the element-hiding stylesheet once per page. */
    private fun injectCosmetic(view: WebView, url: String) {
        if (scriptsBlockedFor(url)) return
        val css = rules.cosmeticCss(url)
        if (css.isEmpty()) return
        val quoted = org.json.JSONObject.quote(css)
        view.evaluateJavascript(
            "(function(){if(document.getElementById('kitten-shields-css'))return;" +
                "var s=document.createElement('style');s.id='kitten-shields-css';s.textContent=$quoted;" +
                "(document.head||document.documentElement).appendChild(s);})()",
            null,
        )
    }

    /** Publishes a new per-site shield snapshot and saves it. */
    private fun changeShields(change: (SiteShields) -> Unit) {
        val next = siteShields.copy()
        change(next)
        siteShields = next
        browserState.shields = next
        updateControls()
    }

    /** Returns the HTTPS address when HTTPS-Only upgrades `url`, else `url`. */
    private fun upgradeForLoad(url: String): String {
        if (!browserState.httpsOnly) return url
        val upgraded = Navigation.upgradeToHttps(url) ?: return url
        val host = SiteShields.hostOf(upgraded) ?: return url
        if (host in exemptHttp) return url
        upgradedHosts += host
        return upgraded
    }

    private fun offerHttpFallback(httpsUrl: String, host: String) {
        if (isFinishing || isDestroyed) return
        val insecure = Navigation.downgradeToHttp(httpsUrl) ?: return
        AlertDialog.Builder(this)
            .setTitle(R.string.https_failed_title)
            .setMessage(R.string.https_failed_message)
            .setNegativeButton(R.string.https_retry, null)
            .setPositiveButton(R.string.https_continue_http) { _, _ ->
                exemptHttp += host
                open(insecure)
            }
            .show()
    }

    private fun reloadPage() {
        current.trackPage(current.url, reset = true)
        current.url?.let { applySite(current, it) }
        current.web?.reload()
    }

    private fun releaseWeb(tab: Tab) {
        val web = tab.web ?: return
        (web.parent as? FrameLayout)?.removeView(web)
        web.destroy()
        tab.web = null
    }

    /** Puts an inactive tab to sleep; it reloads from its address when selected. */
    private fun sleepTab(index: Int) {
        val tab = tabs.getOrNull(index) ?: return
        if (index == selected || tab.web == null) return
        releaseWeb(tab)
        tab.sleeping = true
    }

    /** Frees the least recently used inactive renderers beyond the live limit. */
    private fun sleepExtraTabs() {
        var excess = tabs.count { it.web != null } - MAX_LIVE_TABS
        if (excess <= 0) return
        val inactive = tabs.withIndex().filter { it.index != selected && it.value.web != null }
        for ((_, tab) in inactive.sortedBy { it.value.used }) {
            if (excess <= 0) break
            releaseWeb(tab)
            tab.sleeping = true
            excess--
        }
    }

    private fun saveSession() {
        browserState.saveSession(tabs.map(Tab::snapshot), selected)
    }

    @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
    override fun onBackPressed() {
        if (findBar.visibility == View.VISIBLE) {
            closeFind()
            return
        }
        val web = current.web
        if (web?.canGoBack() == true) web.goBack() else super.onBackPressed()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        outState.putStringArrayList("urls", ArrayList(tabs.map { it.url.orEmpty() }))
        outState.putStringArrayList("groups", ArrayList(tabs.map { it.group }))
        outState.putInt("selected", selected)
        super.onSaveInstanceState(outState)
    }

    override fun onPause() {
        saveSession()
        protectionReport.save()
        tabs.getOrNull(selected)?.web?.onPause()
        super.onPause()
    }

    override fun onResume() {
        super.onResume()
        tabs.getOrNull(selected)?.web?.onResume()
    }

    override fun onDestroy() {
        protectionReport.save()
        content.removeAllViews()
        tabs.forEach { it.web?.destroy() }
        super.onDestroy()
    }

    private fun message(resource: Int, vararg args: Any) =
        Toast.makeText(this, getString(resource, *args), Toast.LENGTH_SHORT).show()

    private fun dp(value: Int): Int = style.dp(value)

    private companion object {
        const val MAX_TABS = 8
        const val MAX_LIVE_TABS = 4
        const val FAVORITE_COLUMNS = 4
    }

    private val groupIds = listOf("blue", "orange", "green", "purple", "pink")
}
