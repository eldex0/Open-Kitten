# Open Kitten and Brave: honest feature parity

Open Kitten 1.0 is an independent Rust browser shell around the Microsoft Edge
WebView2 engine. It borrows Brave's *interface ideas* — tab strip, shields
button with a counter, bookmarks bar, private windows — and deliberately leaves
out everything that phones home.

## Available now (Rust shell)

- Tabs with pinning, middle-click close, `Ctrl+T` / `Ctrl+W` / `Ctrl+Tab`,
  `Ctrl+Shift+T` to reopen a closed tab, `Ctrl+1`…`Ctrl+9`, duplicate tab and
  “close other tabs” from a native tab context menu, and tab search
  (`kitten://tabs`, `Ctrl+Shift+A`).
- A security chip (HTTPS/HTTP), a zoom chip that resets on click, a downloads
  count badge and a per-tab shields counter capped at `99+`.
- Drag-to-reorder tabs, address completions from bookmarks and history, a recent
  pages strip on the new tab page, and per-site permission memory with a
  revocation page (`kitten://permissions`).
- Downloads survive a restart and can be opened or revealed from the list;
  a live download can be paused and resumed (WebView2 pause/resume/can_resume).
- **Independent renderer per tab**: every tab owns a WebView2 controller, child
  window and JavaScript context, so switching keeps scroll, form state and
  back/forward history. Cost: memory grows with the number of open tabs.
- Address and search field, back/forward/reload/home, tab titles from the page
- Brave-style shields: a bundled Adblock Plus filter list (network rules,
  exceptions, `$third-party`, `$domain=` and resource-type options), element
  hiding with `##selector` and `#@#` exceptions, shields switched off per site
  with the remembered state, and scripts blocked per site from the menu
- Brave-style tab groups: five colour groups from the tab context menu, group
  chips in the strip that collapse or expand the group, persisted in the
  session; vertical tabs (left sidebar) as a setting; tab sleep that frees the
  renderer of inactive unpinned tabs (at most eight stay alive) and reloads
  them on selection
- HTTPS-Only by default: plain HTTP loads are upgraded to HTTPS; a failed
  secure load shows a warning page with a per-session HTTP fallback, and
  HTTPS-to-HTTP redirects are refused
- Per-tab tracker counter in the shields button, plus a shields page explaining
  each protection
- Bookmark add/remove (`Ctrl+D`), bookmarks bar (toggleable), bookmarks page,
  bookmark import from HTML/text files
- Searchable local history (`Ctrl+H`) with per-visit deletion and UTC dates,
  clear-history action
- Downloads saved to the `Downloads` folder with a session list (`Ctrl+J`) that
  opens a file, reveals it in Explorer, or clears itself
- Find in page (`Ctrl+F`) with next/previous
- Zoom 25–500 % (`Ctrl +`, `Ctrl -`, `Ctrl 0`), print (`Ctrl+P`), dev tools
  (F12), maximise (F11)
- Private windows (`Ctrl+N` or the menu) that never persist anything
- Twenty languages for the built-in pages and the chrome, full settings page
- Kitten Safe View: off-thread fetch, static-HTML rewrite, JavaScript disabled
- Local JSON persistence per profile, full session restore, no telemetry

## Deliberately different from Brave

- **No Brave Rewards, wallet, VPN, Talk or Tor.** Not planned: they need hosted
  services and accounts.
- **No ads, no affiliate links, no sponsored images, no "partner" deals.**
- **No telemetry or crash reporting at all**, not even opt-in.
- **No extension manager UI.** WebView2 browser extensions are disabled in the
  environment options instead of half-supported.
- **No hosted sync.** Profiles are local JSON; export/import helpers exist in
  code but are not wired to a UI yet.
- **No updater.** Releases are built from source.

## Not implemented yet (don't claim it)

- Custom tab-group names, rename and group colours beyond the five presets;
  collapse state is session-only and group shortcuts do not exist yet.
- Downloading or auto-updating filter lists: the bundled list is curated and
  fixed, and procedural (`#?#`) or regex rules are ignored.
