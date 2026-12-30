<p align="center">
  <img src="assets/icon.png" width="140" alt="Open Kitten logo">
</p>

<h1 align="center">Open Kitten</h1>

<p align="center">
  <strong>A private, Rust-native web browser for Windows, with an Android companion.</strong><br>
  Brave-style shields, HTTPS-Only, local search and Kitten Safe View. Made by <strong>KittenCode x eldex0</strong>.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-stable-orange?logo=rust" alt="Rust">
  <img src="https://img.shields.io/badge/Windows-10%2F11-blue?logo=windows" alt="Windows">
  <img src="https://img.shields.io/badge/Android-8.0%2B-green?logo=android&logoColor=white" alt="Android">
  <img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="GPL-3.0">
  <img src="https://img.shields.io/badge/version-1.1.0-violet" alt="Windows version 1.1.0">
  <img src="https://img.shields.io/badge/tests-205%20Rust%20%2B%2022%20Android-brightgreen" alt="Tests">
</p>

---

## ✨ At a glance

| Item | Detail |
| --- | --- |
| 🎯 Purpose | Private daily browser with no telemetry, account or ad code |
| 🪟 Windows | Rust shell in a Win32 window hosting Microsoft Edge WebView2 |
| 🤖 Android | Kotlin app on Android WebView with a Safari-style layout |
| 🛡️ Shields | Brave model: bundled Adblock Plus list, element hiding, per-site state |
| 🔒 HTTPS-Only | On by default; HTTP fallback per host for the session only |
| 🔎 Search | Local Kitten Search with a bundled index, 7 online engines to choose |
| 📖 Reader | Kitten Safe View fetches up to 5 MiB and renders text without scripts |
| 🧪 Checks | 205 Rust tests, 9 search tests, 22 Android tests, 18 `--self-test` checks |
| 📜 License | GNU GPL v3.0 or later |

> The only network traffic is the pages you open and the searches you type. No telemetry, no remote sync, no affiliate code.

---

## 🖥️ Screenshots

Windows 1.1.0 adds the Brave-style tools; the Android 1.0.0 companion shares the same KittenCode palette:

| Favorites | Page and floating dock |
| --- | --- |
| ![Favorites](assets/screenshots/android-home.png) | ![Page](assets/screenshots/android-page.png) |

| Tabs | Settings |
| --- | --- |
| ![Tabs](assets/screenshots/android-tabs.png) | ![Settings](assets/screenshots/android-settings.png) |

```text
Open Kitten 1.1.0 — Windows · Android 1.0.0
Windows: Win32 window, custom title bar, tabs, shields, Kitten Search
Android: full-screen page, floating bottom address pill, Favorites start page
No telemetry. No account. No ad or affiliate code.
```

---

## 🚀 Quick start

For regular Windows use, download the [Windows installer or portable ZIP](https://github.com/eldex0/Open-Kitten/releases/latest).
Extract the entire portable ZIP before opening `OpenKitten.exe`. The app needs the Microsoft Edge
WebView2 Evergreen Runtime. Close Open Kitten before installing over an existing copy.

The [Android companion](android/README.md) has its own build and a signed APK.

Build and run on Windows:

```powershell
cargo test --manifest-path native/rust/Cargo.toml --workspace
cargo build --release --manifest-path native/rust/kitten-shell/Cargo.toml --bin open-kitten
native/rust/target/release/open-kitten.exe
```

Headless checks and packaging:

```powershell
native/rust/target/release/open-kitten.exe --self-test   # 18 checks, exit 0 on success
./packaging/build-rust.ps1
```

The packaging script runs both Rust test suites, then writes a versioned portable
ZIP, a Rust setup EXE and SHA-256 checksums in `release/`. Use `-DesktopSmoke` to
also run both desktop smoke tests. To sign and verify the browser and installer,
provide `-SigningThumbprint` and `-TimestampUrl` with Windows SDK `signtool.exe` on
PATH and the publisher certificate in the current user's store.

Build Android (JDK 17 and Android SDK 35):

```bash
cd android
./gradlew.bat :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

---

## 🧭 Feature catalog

| Group | Feature | What it does |
| --- | --- | --- |
| 🪟 Windows | Tabs | One WebView2 renderer per tab, pin, drag to reorder, reopen closed tab, `Ctrl+1`…`Ctrl+9` |
| 🗂️ Tabs | Groups | Five colour groups (blue, orange, mint, purple, pink), collapsible chips, kept in the session |
| 🗂️ Tabs | Vertical tabs | Settings toggle turns the chrome into a left sidebar with tabs and toolbar |
| 🗂️ Tabs | Tab sleep | At most 8 live renderers; inactive tabs reload from their URL when selected |
| 🛡️ Shields | Per-site shields | Bundled list blocks ad and tracker hosts, hides elements, counts blocks per tab |
| 🛡️ Shields | Script blocking | Per-site script switch in the menu; HTTPS to HTTP redirects are refused |
| 🔒 Privacy | HTTPS-Only | Typed addresses, links and navigations are upgraded; session fallback when HTTPS fails |
| 🔎 Search | Kitten Search | Local inverted index (10,000+ domains), BM25, `site:`, `intitle:`, quoted phrases, `-word` |
| 🔎 Search | Online engines | Brave, Qwant, DuckDuckGo, Google, Bing, Ecosia and Startpage |
| 📖 Reader | Kitten Safe View (`Ctrl+E`) | Static text page, JavaScript off, no iframes or remote images |
| 🕶️ Privacy | Private windows | No history, bookmarks or session saved |
| 👤 Profiles | Local accounts | `kitten://accounts` holds one profile folder per account; switching restarts the browser |
| 🔐 Permissions | Site permissions | Camera, microphone, location, notifications, clipboard, files; remembered per site, revocable on `kitten://permissions` |
| 📥 Downloads | `kitten://downloads` | Collision-free names, pause and resume live downloads, open, reveal or clear |
| 🧹 Cleanup | Link cleanup | Known tracking parameters removed; history and bookmarks pruned entry by entry |
| 🗣️ Languages | 20 languages | Chrome and built-in pages, English fallback |
| 💾 Profile files | Safe writes | Temporary file plus `.bak` copy, so a crash costs one update, not the profile |
| 🤖 Android | Mobile app | Safari-style layout, Favorites start page, tab cards, shields, HTTPS-Only, find, desktop site, zoom, settings |

---

## ⚙️ Windows controls

| Shortcut | Action |
| --- | --- |
| `Ctrl+T` / `Ctrl+W` | New tab / close tab |
| `Ctrl+Shift+T` | Reopen the last closed tab |
| `Ctrl+Tab` | Next tab |
| `Ctrl+1`…`Ctrl+9` | Jump to a tab |
| `Ctrl+F` | Find bar with next, previous and found indicator |
| `Ctrl+E` | Open Kitten Safe View |
| `Ctrl+Shift+A` | Search open tabs on `kitten://tabs` |

| Page | Use |
| --- | --- |
| `kitten://accounts` | Create, open or delete local accounts |
| `kitten://downloads` | Download list, pause, resume, open, clear |
| `kitten://permissions` | Review and revoke remembered site permissions |
| `kitten://privacy` | What shields block and the current defaults |
| `kitten://tabs` | Search open tabs |
| `kitten://index` | Local index size, clear visited pages |
| `kitten://search?q=…` | Local Kitten Search |

---

## 🛠️ Commands and installer

| Command or option | What it does |
| --- | --- |
| `open-kitten.exe` | Launch the browser |
| `--native-frame` / `OPEN_KITTEN_NATIVE_FRAME=1` | Use the Windows title bar and Snap Layouts |
| `--engine` | Static Win32 preview of the home page painted by Kitten Engine |
| `--engine-render=<png>` | Export that preview as a PNG file |
| `--self-test` | 18 headless checks: URL policy, shields, Safe View limit, search, store, WebView2 |
| `--ui-smoke-test` / `--private-smoke-test` | Desktop smoke tests (need a desktop session) |
| `OpenKitten-Setup.exe --check` | Print the install plan without writing anything |
| `OpenKitten-Setup.exe --silent` | Install without the wizard |
| `OpenKitten-Setup.exe --license` | Show the licensing notice |
| `OpenKitten-Setup.exe --uninstall` | Remove installed application files, keep other files |

The installer uses Windows PowerShell and Windows Forms for the wizard, embeds
the browser, creates a Start Menu shortcut and registers an uninstall entry in
`%LOCALAPPDATA%\Programs\OpenKitten`. For an update, it reuses the registered
folder and preserves browser profiles.

---

## 🔐 Security, privacy and limits

- 🚫 No telemetry, no online account, no remote sync and no ad or affiliate code.
- 🛡️ Shield filtering and URL cleanup run locally; the filter list, tracker table and parameter list live in `native/rust/security_core/src/`.
- 🔒 HTTPS-Only fallback applies to one host during the current session only.
- 📖 Kitten Safe View is a reduced reading mode, not a security boundary; see `SECURITY.md`.
- 🕶️ Private windows never save history, bookmarks or session.
- 🔐 Site permissions are only granted on an explicit answer and stay in the profile.
- 💾 History, bookmarks, preferences and session are JSON files in `%LOCALAPPDATA%\Open Kitten\Default` (override with `OPEN_KITTEN_DATA_DIR`).
- 🖥️ Profile folders: WebView2 refuses a read-only folder, so the browser falls back to `%APPDATA%`, then to `Open Kitten Data` next to the executable.
- 🛡️ The filter list is bundled and curated: no list download or auto-update, and procedural (`#?#`) or regex rules are ignored.
- 🧩 No extension manager UI; WebView2 extensions are disabled on purpose.
- 📥 Pause and resume work for live downloads only; a download cannot resume after the browser restarts.
- 🤖 Android: the signing keystore and its passwords stay out of Git; the APK is signed locally.
- 📄 Report a vulnerability with `SECURITY.md`.

---

## ⚠️ Known limitations

- Tab groups use five fixed colour names; there is no custom group name, rename or persisted collapse state.
- Each awake tab keeps its own Chromium renderer (up to eight); sleeping tabs reload from their URL and lose scroll position and form state.
- Releases can be signed during packaging; updates are installed manually.
- The Windows title bar is drawn by the browser itself; the Snap Layouts hover on the maximize button is not integrated yet (`--native-frame` provides them).
- Android has no vertical sidebar on phones, no pause or resume for downloads, and no CI job yet.

---

## 📁 Project structure

```text
Open-Kitten/
├── native/rust/                    # Windows browser, Rust workspace
│   ├── kitten-shell/src/           # Win32 + WebView2 shell, chrome, pages, shortcuts
│   ├── kitten-engine/              # HTML parser, CSS, layout, URL policy, PNG output
│   ├── kitten-setup/               # Pure Rust installer with embedded payload
│   └── security_core/              # Filter list engine, tracker and parameter tables
├── android/                        # Android app (Kotlin + Gradle), see android/README.md
├── kitten-search-rs/               # Standalone search index crate (own workspace)
├── packaging/                      # Portable ZIP and installer build script
├── assets/                         # Icon and README screenshots
├── docs/                           # Contracts and notes
├── .github/workflows/windows.yml   # CI: tests, clippy, release build, self-test
├── CODEX.md                        # Project state and follow-ups
├── SECURITY.md
├── THIRD_PARTY_NOTICES.md
├── LICENSE
└── README.md
```

---

## 🧪 Development

```powershell
cargo test --workspace --manifest-path native/rust/Cargo.toml        # 205 Rust tests
cargo test --manifest-path kitten-search-rs/Cargo.toml              # 9 search tests
cargo build --release --manifest-path native/rust/kitten-shell/Cargo.toml --bin open-kitten
cargo clippy --workspace --all-targets --manifest-path native/rust/Cargo.toml
native/rust/target/release/open-kitten.exe --self-test              # 18 checks
```

Android (JDK 17, Android SDK Platform 35):

```bash
cd android
./gradlew.bat :app:testDebugUnitTest :app:lintDebug :app:assembleDebug   # 22 tests, lint, APK
```

The Windows CI runs both Rust test suites, clippy (warnings reported, not blocking
yet), the release build and the headless self-test on `windows-latest`. Android
has no CI job yet. Design notes live in `docs/` (`BRAVE_PARITY.md`,
`KITTEN_ENGINE.md`, `OPEN_KITTEN_1.0.md`, `IMPROVEMENTS.md`).

---

## 📜 License

Open Kitten source is distributed under the GNU GPL v3.0 or later. Third-party
components keep their own licenses; see `THIRD_PARTY_NOTICES.md`. The Android
app bundles the Geist font under the SIL Open Font License
(`android/app/src/main/assets/licenses/Geist-OFL.txt`).

---

Made with 🐱 by **KittenCode x eldex0**.
