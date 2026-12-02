# Open Kitten 2.0 release checklist

## Rust browser (primary)

- `cargo test --manifest-path native/rust/Cargo.toml --workspace --locked` passes.
- `cargo build --release --manifest-path native/rust/kitten-shell/Cargo.toml --bin open-kitten --locked` succeeds.
- `open-kitten.exe --self-test` prints `18 of 18 checks passed` and exits 0.
- `WebView2Loader.dll` is beside the executable and the Evergreen runtime is
  detected by the self-test.
- `--ui-smoke-test` and `--private-smoke-test` exit 0 on a machine with a desktop.
- Manual pass: open two tabs, pin one, switch between them, close one with
  middle-click, reopen it with `Ctrl+Shift+T`.
- Manual pass: `Ctrl+1`…`Ctrl+9` select tabs, right-clicking a tab opens the
  native tab menu, `Ctrl+Shift+A` lists open tabs.
- Manual pass: history and bookmarks rows delete individually; downloads open,
  reveal and clear from `kitten://downloads`.
- Manual pass: scroll a page, switch tab and come back — position and
  back/forward history must be intact (each tab has its own renderer).
- Manual pass: open 8 tabs and check that memory grows smoothly and no tab shows
  a blank white view (controller creation failure).
- Manual pass: `Ctrl+F` finds text and reports not-found for garbage.
- Manual pass: a `target="_blank"` link opens a new tab instead of doing nothing.
- Manual pass: a download lands in `Downloads` and appears on `kitten://downloads`.
- Manual pass: `Ctrl+N` opens a private window; nothing is written to the profile
  after closing it.
- Manual pass: settings toggles (shields, bookmarks bar, session restore, password
  autosave, language, engine) survive a restart.
- Manual pass: shields counter increases on a page with a tracking pixel.
- Manual pass: `Ctrl+E` renders Safe View with JavaScript disabled and the page's
  scripts do not run.
- Typing a bare letter in a page must never trigger a shortcut (only Ctrl
  combinations and function keys are bound).

## Legacy C++/Qt shell (reference only)

- Only required if `packaging/build.ps1` is used: CMake + Qt 6 + MSVC and
  `ctest` must pass, and the packaged `OpenKitten.exe --self-test` must succeed.

## Release hygiene

- No profile, cache, session or bundled index is packaged.
- SHA-256 hashes are generated for every packaged file.
- Docs match the shipped Rust shell; nothing listed in `docs/BRAVE_PARITY.md`
  under "Not implemented yet" is advertised elsewhere.
