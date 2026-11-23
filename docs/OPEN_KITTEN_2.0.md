# Open Kitten 2.0 release definition

Open Kitten 2.0 is a Rust-native browser for Windows:

1. **`kitten-shell`** owns the browser: Win32 window, one HTML chrome strip plus
   one WebView2 renderer per tab (own controller, child window and JavaScript
   context), navigation and resource policy, shields, bookmarks, history,
   downloads, private windows, local accounts, settings and JSON persistence.
2. **WebView2** supplies an evergreen Chromium backend for modern sites.
3. **`kitten-engine`** parses documents for Kitten Safe View (HTML, CSS, layout
   primitives, URL policy), and **`kitten-security-core`** filters tracking hosts
   and parameters. Both are pure Rust libraries with no runtime dependency.
4. **Kitten Search** is the default engine and it runs locally: `local_search.rs`
   builds an inverted index (term → postings with term frequencies) over a
   curated catalogue plus the text of the pages you visit, extracts through
   WebView2, and ranks with BM25 over weighted fields. Accent folding, French/
   English stemming, prefix expansion, quoted phrases and the `site:` / `intitle:`
   filters work offline; `kitten://search` renders the results, `kitten://index`
   shows the vocabulary and clears visited pages, and no query leaves the machine.

Release contents: `OpenKitten.exe`, `WebView2Loader.dll`, and (for the legacy
Qt build only) the Qt runtime. User profiles, caches and sessions are never
packaged — they are created on first launch under
`%LOCALAPPDATA%\Open Kitten\Default`. Quand ce dossier n'est pas inscriptible,
le shell se replie sur `%APPDATA%`, puis sur `Open Kitten Data` à côté de
l'exécutable, et indique le dossier retenu sur stderr : WebView2 refuse de
démarrer avec un profil en lecture seule (`E_UNEXPECTED`).

No telemetry, no analytics, no remote account and no remote sync exist in this
codebase: accounts are local profile folders listed in `accounts.json`, and
switching one only restarts the shell on the other folder. The search endpoint and the tracker lists are the only built-in
destinations, both documented in settings and on `kitten://privacy`.

## Scope of 2.0

Shipped: tabs with pinning, address/search bar, back/forward/reload/home, shields
with a per-tab counter, find in page, bookmarks with bar and import, searchable
history, session restore, private windows, downloads list, zoom, print, dev
tools, ten languages for the pages and the chrome, a language picker on the new
tab, a default zoom, local accounts with creation/switching/deletion, off-thread
Safe View with JavaScript disabled, and a full settings page.

Each tab keeps its own renderer, so tab switching preserves scroll position,
form state and back/forward history; memory grows with open tabs, and tab
suspension is a future step.

Explicitly out of scope for 2.0: hosted services (Rewards, VPN, Talk), extension
management UI, sync, updater, and tab groups/vertical tabs.
