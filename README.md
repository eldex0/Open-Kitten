# Open Kitten 1.0.0

For regular Windows use, download the [Windows installer or portable ZIP](https://github.com/eldex0/Open-Kitten/releases/latest).
Extract the entire portable ZIP before opening `OpenKitten.exe`. The app needs the Microsoft Edge WebView2
Evergreen Runtime. Close Open Kitten before installing over an existing copy.

An [Android preview](android/README.md) is available as a separate build.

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
  (over 10,000 website domains plus curated entries) that grows with the pages you visit and the bookmarks
  you save: the text of each visited page is extracted through WebView2 and
  indexed, so `kitten://search?q=…` never leaves the computer. Ranking is BM25
  over weighted fields (title, tags, host, description, page text) with accent
  folding, light French/English stemming, prefix expansion, a title-coverage
  boost, quoted phrases, `site:` and `intitle:` filters, highlighted snippets
  and a boost for pages you already use; `kitten://index` shows the vocabulary
  size and clears visited pages. The address bar searches with the selected
  engine. Bare hosts are upgraded to HTTPS. Brave Search, Qwant, DuckDuckGo,
  Google, Bing, Ecosia and Startpage can be selected in Settings. Kitten Search
  also supports `-word` to exclude matching results from a local search.
- **Shields per site (Brave model)**: a bundled Adblock Plus filter list
  blocks known ad and tracker hosts before the request leaves the browser,
  hides ad elements with `##selector` rules and counts blocked requests per
  tab. The toolbar shield button turns shields off or on for the current site
  only and remembers that choice (`shields.json`); the menu can block scripts
  for the current site; the settings switch turns shields off for every site.
  HTTPS to HTTP redirects are refused. Twenty languages cover the built-in pages and the
  chrome (toolbar, menu, find bar), picked on the new tab or in settings; a
  string a catalogue does not translate falls back to English.
- **HTTPS-Only** is on by default: typed addresses, link clicks and
  navigations over plain HTTP are upgraded to HTTPS first. When the secure
  load fails, a warning page offers to continue to the unencrypted HTTP
  version for that host during the session only. The switch sits in Settings.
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
  `kitten://downloads` page showing size and state for the session. A running
  download can be paused and resumed from that page (or resumed when the
  server interrupted it and the download is resumable).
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
- **Brave-style tab groups**: the tab context menu assigns a tab to one of
  five colour groups (blue, orange, mint, purple, pink). Grouped tabs show a
  colour chip; clicking it collapses or expands the group. Groups survive a
  restart through the session file.
- **Vertical tabs**: the Settings toggle `Vertical tabs (sidebar)` turns the
  chrome into a left sidebar that holds the tab list and the toolbar.
- **Tab sleep**: at most eight renderers stay alive. Older inactive unpinned
  tabs go to sleep (their renderer is freed and the page reloads when selected
  again); the tab context menu can put a tab to sleep by hand. Sleeping tabs
  lose scroll position and form state.
- Profile files are written through a temporary file and a `.bak` copy is kept,
  so a crash mid-write costs one update instead of the whole profile.

## Known limitations (read before using it as a daily driver)

- Tab groups use the five fixed colour names; there is no custom group name,
  rename or persisted collapse state.
- Each awake tab keeps its own Chromium renderer (up to eight); sleeping tabs
  reload from their URL.
- Releases can be signed during packaging. Updates are installed manually.
- No extension manager UI (WebView2 extensions are disabled intentionally).
- The shield filter list is bundled and curated; it does not download or
  auto-update external lists, and procedural (`#?#`) or regex rules are ignored.
- Kitten Safe View is a reduced reading mode, not a security boundary; see
  `SECURITY.md`.
- Downloads are listed from `downloads.json` and survive a restart. Pause and
  resume work for live downloads only: a download cannot resume after the
  browser restarts.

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

Packaging runs both Rust test suites, then writes a versioned portable ZIP,
a Rust setup EXE and SHA-256 checksums in `release/`.
Use `-DesktopSmoke` to also run both desktop smoke tests. To sign and verify the browser and
installer, provide `-SigningThumbprint` and `-TimestampUrl` with Windows SDK
`signtool.exe` on PATH and the publisher certificate in the current user's store.

Double-click the bundled Rust installer to choose a folder and whether to
open the browser after installation. It uses Windows PowerShell and Windows
Forms for the wizard, embeds the browser, creates a Start Menu shortcut and
registers an uninstall entry. The default destination is
`%LOCALAPPDATA%\Programs\OpenKitten`. For an update, the wizard reuses the
registered installation folder and preserves browser profiles. `--silent`
uses the same destination rules without opening the wizard.
`OpenKitten-Setup.exe --check` prints the plan
without writing anything. `--license` shows the licensing notice and
`--uninstall` removes installed application files while preserving other files.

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
    accounts.rs        local accounts: names, active folder, switching
    permissions.rs     per-site permission memory
    shields.rs         per-site shields: on/off and script blocking
    trusted_page.rs    nonce that authenticates internal-page messages
    presenter.rs       Kitten Engine canvas to Win32 DIB
native/rust/kitten-engine/     HTML parser, CSS, layout, URL policy, PNG output
native/rust/security_core/     tracker host/parameter filtering
kitten-search-rs/              standalone search index crate (own workspace)
packaging/                     Windows installer and portable ZIP build script
```

## Window

The browser draws its own title bar: the minimize, maximize and close buttons sit
at the right of the tab strip, and dragging the strip's empty space (or the small
grip beside it) moves the window. The chrome and the internal pages use the
KittenCode palette: `#0b0c1a` background, `#9164ed` purple accent, `#c6b0ff`
bright text, `#ffb567` orange and `#a4ffdc` mint, with glass cards and pill
buttons. The Windows title bar is gone, but
`WS_THICKFRAME` stays, so the window still resizes, snaps and casts a shadow.
Run with `--native-frame` or set `OPEN_KITTEN_NATIVE_FRAME=1` to use the Windows
title bar and its Snap Layouts. Run with `--engine` for a static Win32 preview
of the internal home page painted by Kitten Engine, or
`--engine-render=engine-home.png` to export the preview from the command line.

## Privacy

- Nothing is sent anywhere except requests for pages you open and queries you
  search. There is no analytics endpoint in the source.
- History, bookmarks, preferences and the session are JSON files in
  `%LOCALAPPDATA%\Open Kitten\Default` (override with `OPEN_KITTEN_DATA_DIR`).
  WebView2 refuses a read-only profile folder, so when that one cannot be used
  the browser falls back to `%APPDATA%`, then to `Open Kitten Data` next to the
  executable, and reports the folder it kept on stderr.
- Shield filtering and URL cleanup run locally; the bundled filter list
  (`shields_list.txt`), tracker table and parameter list live in
  `native/rust/security_core/src/`.
- `kitten://privacy` lists exactly what is blocked, and settings state the
  default search endpoint.

## License

Open Kitten source is distributed under the GNU GPL v3.0 or later. Third-party
components keep their own licenses; see `THIRD_PARTY_NOTICES.md`.
