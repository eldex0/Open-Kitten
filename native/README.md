# Native architecture

Open Kitten 2.0's native code is Rust:

- `kitten-engine` — HTML parser, CSS, layout primitives and URL policy in pure
  Rust. It serves Kitten Safe View and a static Win32 preview.
- `kitten-security-core` — tracking-host and tracking-parameter filtering,
  linked directly, so protection is always present.
- `kitten-shell` — the browser: a Win32 window hosting two WebView2 views (an
  HTML chrome strip and the page content), plus navigation/resource policy,
  built-in pages, Safe View reader, downloads, session and JSON persistence.

The legacy C++/Qt shell under `native/src` and `native/include` is a reference
implementation only. Its CMake targets are opt-in with
`-DOPEN_KITTEN_BUILD_LEGACY=ON`. Add `-DOPEN_KITTEN_BUILD_UI=OFF` for the
legacy engine tests without Qt.

## Module map (`kitten-shell`)

| Module | Responsibility |
|---|---|
| `main.rs` | window, views, `App` state, chrome commands, shortcuts, event wiring |
| `chrome.rs` | tab strip, toolbar, shields, bookmarks bar, find bar (HTML + JSON state) |
| `pages.rs` | new tab, shields, settings, accounts, history, bookmarks, error pages |
| `downloads.rs` | download file naming and `kitten://downloads` |
| `selfcheck.rs` | headless `--self-test` |
| `safeview_async.rs` | worker-thread Safe View fetch, timer polled render |
| `policy.rs`, `fetch.rs`, `net.rs` | navigation/resource policy, fetch limits, HTTP |
| `search.rs` | engine table, local `kitten://search` endpoint, query codecs |
| `local_search.rs` | inverted index, BM25 ranking, page-text ingestion |
| `store.rs`, `prefs.rs`, `session.rs`, `history.rs`, `profile.rs` | persistence |
| `localization.rs` | ten languages for the built-in pages and the chrome |
| `accounts.rs` | local accounts: names, active folder, creation, switching, limits |
| `reader.rs`, `safe_view.rs` | sanitized reader output |
| `url_input.rs`, `tab.rs` | address resolution, per-tab history helper |

The engine core is UI-independent and testable without a window; browser policy
and persistence live in `kitten-shell` rather than leaking into the parser or
layout library.

## Building

```powershell
cargo test  --manifest-path rust/Cargo.toml --workspace
cargo build --release --manifest-path rust/kitten-shell/Cargo.toml --bin open-kitten
cargo test  --manifest-path rust/kitten-shell/Cargo.toml
```

`build.rs` links `WebView2Loader.dll.lib` from
`third_party/webview2/build/native/x64` and copies `WebView2Loader.dll` next to
the executable. The WebView2 Evergreen runtime must be installed.
