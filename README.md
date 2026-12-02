# Open Kitten 2.0

Open Kitten is a private, Rust-native web browser for Windows. The browser you
ship is `native/rust/kitten-shell`: a Win32 window hosting Microsoft Edge
WebView2 for page rendering, with the whole browser shell — tabs, toolbar,
shields, bookmarks, history, downloads, settings, persistence — written in Rust.

There is **no telemetry, no online account, no remote sync and no ad or affiliate code**.
The only network traffic is the pages you open and the searches you type.

## What it does

Interface (HTML/CSS chrome rendered in its own WebView2 view):

- Brave-style dark tab strip with pinned tabs (right-click a tab to pin),
  middle-click to close, `Ctrl+T` / `Ctrl+W` / `Ctrl+Tab`.
- **One WebView2 renderer per tab**: switching tabs keeps each page's scroll
  position, form state and back/forward history.
- Toolbar: back, forward, reload, home, address + search field, bookmark star,
  find, downloads, menu.
- **Shields** button with a per-tab counter of blocked tracker requests.
- Bookmark bar that can be shown or hidden (setting is persisted).
- Find bar (`Ctrl+F`) with next/previous and a found/not-found indicator.
- Menu: accounts, new tab, reopen closed tab, duplicate tab, new private
  window, history, downloads, bookmarks, local index, tab search, downloads
  folder, shields, settings, zoom reset, bookmark import, about, quit.
- Reopen the last closed tab (`Ctrl+Shift+T`), search open tabs on
  `kitten://tabs` (`Ctrl+Shift+A`), duplicate or close other tabs from a native
  tab context menu, and jump to a tab with `Ctrl+1`…`Ctrl+9`.
- A security chip shows HTTPS or plain HTTP, a zoom chip appears away from
  100 %, and the downloads button carries a count.

Behaviour:

- **Kitten Search is the default engine and it is local.** Queries are answered
  on this machine from a real inverted index shipped inside the executable
  (about 65 curated sites) that grows with the pages you visit and the bookmarks
  you save: the text of each visited page is extracted through WebView2 and
  indexed, so `kitten://search?q=…` never leaves the computer. Ranking is BM25
  over weighted fields (title, tags, host, description, page text) with accent
  folding, light French/English stemming, prefix expansion, a title-coverage
  boost, quoted phrases, `site:` and `intitle:` filters, highlighted snippets
  and a boost for pages you already use; `kitten://index` shows the vocabulary
  size and clears visited pages. The address bar searches with the selected
  engine; bare hosts are upgraded to HTTPS. Other engines (Brave Search, Qwant,
  DuckDuckGo) stay selectable in settings, which also shows the active endpoint.
- Tracker hosts are blocked before the request leaves the browser, and HTTPS to
  HTTP redirects are refused. Ten languages cover the built-in pages and the
  chrome (toolbar, menu, find bar), picked on the new tab or in settings; a
  string a catalogue does not translate falls back to English.
- **Local accounts**: each account owns a profile folder (`accounts.json` at the
  data root records names and which one is active) holding its own history,
  bookmarks, session, preferences and search index. Create, open or delete them
  on `kitten://accounts` — switching restarts the browser on the other profile,
  nothing is synced, and the first account keeps the historical `Default`
  folder so existing data survives.
- **Kitten Safe View** fetches a page on a worker thread (never blocking the UI),
  rewrites it to static HTML and turns JavaScript off in the engine before
  rendering. No scripts, iframes or remote images.
- Every tab's URL, pinned flag and title are persisted; the whole session is
  restored on startup when the option is on. Private windows never save
  history, bookmarks or session.
- Downloads go to your `Downloads` folder with a collision-free file name and a
  `kitten://downloads` page showing size and state for the session.
- Site permissions (camera, microphone, location, notifications, clipboard,
  files) ask with a localized native dialog. The explicit answer is remembered
  per site in the profile and can be revoked on `kitten://permissions`; nothing
  is inferred or shared.
- History and bookmarks can be pruned entry by entry; downloads are kept across
  sessions and can be opened, revealed in Explorer or cleared from
  `kitten://downloads`.
- Tabs can be dragged to reorder them; the address bar completes from bookmarks
  and history; the new tab page lists recent pages; `kitten://tabs` searches
  open tabs.
- Profile files are written through a temporary file and a `.bak` copy is kept,
  so a crash mid-write costs one update instead of the whole profile.

## Known limitations (read before using it as a daily driver)

- No tab groups or vertical tabs.
- Each tab keeps its own Chromium renderer, so memory grows with open tabs.
- There is no updater and no signed release feed; build from source.
- No extension manager UI (WebView2 extensions are disabled intentionally).
- Kitten Safe View is a reduced reading mode, not a security boundary; see
  `SECURITY.md`.
- Downloads are listed from `downloads.json` and survive a restart; there is
  no pause/resume.

## Build, test and run

Requirements: stable Rust, the Microsoft Edge WebView2 Evergreen runtime.

```powershell
cargo test  --manifest-path native/rust/Cargo.toml --workspace
cargo build --release --manifest-path native/rust/kitten-shell/Cargo.toml --bin open-kitten
native/rust/target/release/open-kitten.exe
```

Verification that works without a desktop (used by CI):

```powershell
native/rust/target/release/open-kitten.exe --self-test   # 18 checks, exit 0 on success
```

`--self-test` checks the URL policy, tracker matching, tracking-parameter
stripping, HTTPS-downgrade refusal, the 5 MiB Safe View limit, the local search
engine and its endpoint, offline index answers, address-input resolution,
session caps, preference defaults, the WebView2 runtime, the packaged loader DLL
and a profile-store round trip. It exits non-zero and prints the failing check
otherwise.

Optional smoke tests (need a desktop session):

```powershell
native/rust/target/release/open-kitten.exe --ui-smoke-test
native/rust/target/release/open-kitten.exe --private-smoke-test
```

Packaging (runs the tests and the self-test first): `packaging/build-rust.ps1`
writes `release/OpenKitten-2.0.0-portable.zip` and
`release/OpenKitten-2.0.0-setup.exe`.

The installer is `kitten-setup`, written in Rust and depending on no external
tool: it embeds the browser, installs into
`%LOCALAPPDATA%\Programs\OpenKitten`, creates a Start Menu shortcut and
registers an uninstall entry. `OpenKitten-Setup.exe --check` prints the plan
without writing anything, and `--uninstall` removes the shortcut, the entry and
the files. `packaging/installer.iss` remains as an optional Inno Setup path.

```powershell
./packaging/build-rust.ps1
```

## Source layout

```text
native/rust/kitten-shell/src/
    main.rs            Win32 + WebView2 wiring, App state, commands, shortcuts
    chrome.rs          tabs / toolbar / shields / find bar (HTML + state JSON)
    pages.rs           new tab, shields, settings, history, bookmarks, errors
    downloads.rs       file naming and kitten://downloads
    selfcheck.rs       headless --self-test
    safeview_async.rs  off-thread Safe View fetch + render
    policy.rs          navigation and resource policy
    fetch.rs, net.rs   Safe View fetch policy and transport
    search.rs          engine table, local Kitten Search endpoint, query codecs
    local_search.rs    inverted index, BM25 ranking, page-text ingestion
    store.rs, prefs.rs, session.rs, history.rs, profile.rs, localization.rs
native/rust/kitten-engine/     HTML parser, CSS, layout, URL policy (no deps)
native/rust/security_core/     tracker host/parameter filtering
native/src, native/include/    legacy C++/Qt shell (reference only, not built by cargo)
kitten-search/, kitten-search-rs/  optional search index service and its Rust port
packaging/                     build-rust.ps1 (Rust), build.ps1 (legacy C++/Qt)
```

## Window

The browser draws its own title bar: the minimize, maximize and close buttons sit
at the right of the tab strip, and dragging the strip's empty space (or the small
grip beside it) moves the window. The chrome and the internal pages use the
KittenCode palette: `#0b0c1a` background, `#9164ed` purple accent, `#c6b0ff`
bright text, `#ffb567` orange and `#a4ffdc` mint, with glass cards and pill
buttons. The Windows title bar is gone, but
`WS_THICKFRAME` stays, so the window still resizes, snaps and casts a shadow.
Set `OPEN_KITTEN_NATIVE_FRAME=1` to bring the system title bar back.

## Privacy

- Nothing is sent anywhere except requests for pages you open and queries you
  search. There is no analytics endpoint in the source.
- History, bookmarks, preferences and the session are JSON files in
  `%LOCALAPPDATA%\Open Kitten\Default` (override with `OPEN_KITTEN_DATA_DIR`).
  WebView2 refuses a read-only profile folder, so when that one cannot be used
  the browser falls back to `%APPDATA%`, then to `Open Kitten Data` next to the
  executable, and reports the folder it kept on stderr.
- Tracker blocking and URL cleanup run locally; the tracker list and parameter
  list live in `native/rust/security_core/src/lib.rs`.
- `kitten://privacy` lists exactly what is blocked, and settings state the
  default search endpoint.

## License

Open Kitten source is distributed under the GNU GPL v3.0 or later. Third-party
components keep their own licenses; see `THIRD_PARTY_NOTICES.md`.
