<p align="center">
  <img src="../assets/icon.png" width="120" alt="Open Kitten logo">
</p>

<h1 align="center">Open Kitten for Android</h1>

<p align="center">
  <strong>The Open Kitten browser on Android, with a Safari-style layout and Brave-model shields.</strong><br>
  Kotlin app on Android WebView, Android 8.0 or later. Made by <strong>KittenCode x eldex0</strong>.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Kotlin-2.2-7F52FF?logo=kotlin&logoColor=white" alt="Kotlin">
  <img src="https://img.shields.io/badge/Android-8.0%2B-green?logo=android&logoColor=white" alt="Android 8.0+">
  <img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT">
  <img src="https://img.shields.io/badge/version-1.0.0-violet" alt="Version 1.0.0">
  <img src="https://img.shields.io/badge/tests-22%20passing-brightgreen" alt="Tests">
</p>

---

## ✨ At a glance

| Item | Detail |
| --- | --- |
| 🎯 Purpose | Private mobile browser with no telemetry, account or ad code |
| 📱 Interface | Safari layout: full-screen page, floating bottom address pill, Favorites start page, tab cards |
| 🧩 Core | Kotlin + Android WebView, minSdk 26, targetSdk 35, no JavaScript bridge |
| 🛡️ Shields | Brave model: bundled Adblock Plus list, element hiding, per-site shield and script switches |
| 🔒 HTTPS-Only | On by default; HTTP fallback per host for the session, with a warning dialog |
| 🧭 Page tools | Find on Page, per-site desktop version, per-site text zoom from 50% to 200% |
| ⚙️ Settings | HTTPS-Only, search engine, shields, clear cookies and cache, tab options, versions |
| 🎨 Style | KittenBot Studio / KittenCode palette and Geist type |
| 📜 License | MIT |

> Android 8.0 or later with a current Android System WebView. The Windows browser lives in the repository root.

---

## 🖥️ Screenshots

| Favorites | Page and floating dock |
| --- | --- |
| ![Favorites](../assets/screenshots/android-home.png) | ![Page](../assets/screenshots/android-page.png) |

| Tabs | Settings |
| --- | --- |
| ![Tabs](../assets/screenshots/android-tabs.png) | ![Settings](../assets/screenshots/android-settings.png) |

```text
Open Kitten 1.0.0 — Android
Page fills the screen; no top header.
Bottom dock: shield · address · reload · menu / back · forward · share · bookmarks · tabs
Start page: Favorites grid. Tab switcher: cards.
```

---

## 🚀 Quick start

Install the signed APK on a phone with Android 8.0 or later. If a debug build is
already installed, uninstall it first: the signed APK uses a different key.

Build and test with JDK 17 and Android SDK Platform 35:

```bash
cd android
export JAVA_HOME=/path/to/jdk17
export ANDROID_HOME=/path/to/android-sdk

# Unit tests, lint and debug APK
./gradlew.bat :app:testDebugUnitTest :app:lintDebug :app:assembleDebug

# Signed release APK (needs keystore.properties, see Release signing)
./gradlew.bat :app:assembleRelease
adb install -r app/build/outputs/apk/release/app-release.apk
```

Outputs:

```text
app/build/outputs/apk/debug/app-debug.apk       debug-signed test build
app/build/outputs/apk/release/app-release.apk   release build, signed when keystore.properties exists
```

---

## 🧭 Feature catalog

| Group | Feature | What it does |
| --- | --- | --- |
| 🧭 Navigation | Address pill | Opens web addresses; other text goes to the chosen search engine |
| 🔎 Search | Search engines | DuckDuckGo (default), Google, Bing, Ecosia |
| 🔒 Privacy | HTTPS-Only | Typed addresses, bookmarks, history entries and links over HTTP are upgraded first |
| 🖥️ Pages | Desktop site | Per-site switch sends the desktop Chrome user agent and reloads the page (`siteDesktop`) |
| 🔍 Pages | Find on Page | Bar above the dock with match count, previous, next and close; matches are highlighted |
| 🔎 Pages | Page zoom | Per-site text zoom from 50% to 200% in 10% steps (`siteZoom`) |
| 🛡️ Shields | Per-site shields | Bundled list blocks ad and tracker requests and hides page elements |
| 🛡️ Shields | Script blocking | Per-site switch turns JavaScript off for the site |
| 📊 Shields | Privacy report | Blocked requests for the current page and by tracker domain over 30 days |
| 🍪 Privacy | Clear data | Clears cookies, site data, cache, form data and browsing history after confirmation |
| 🗂️ Tabs | Tab cards | Up to 8 tabs in a grid or list, close, duplicate, recent closed pages |
| 🗂️ Tabs | Tab groups | Five colours (blue, orange, green, purple, pink), fold or unfold with a chip |
| 🗂️ Tabs | Tab sleep | At most 4 live renderers; inactive tabs reload from their address when selected |
| ⭐ Library | Favorites and history | Start page grid, bookmark toggle in the menu, history list with clear button |
| 📖 Reading | Kitten Safe View | Fetches up to 5 MiB of HTML and shows readable text in native controls |
| ⚙️ Settings | Settings panel | HTTPS-Only, search engine, shields, clear data, tab settings, app and WebView versions |
| 📤 Sharing | Share page | Sends the cleaned address to Android's share sheet |
| 📥 Downloads | DownloadManager | HTTP and HTTPS downloads available without signing in |

---

## 📱 Controls

| Control | Action |
| --- | --- |
| Shield icon in the pill | Open the privacy report and per-site shield switches |
| Address field | Open the keyboard after the finger lifts; Enter opens or searches |
| Reload | Reload the page, or reopen the address of a sleeping tab |
| `⋯` menu | Bookmark toggle, desktop site, zoom, Find on Page, tabs, history, bookmarks, Safe View, share, downloads, settings |
| `‹` / `›` | Back and forward |
| Share button | Share the current page |
| Bookmarks button | Open bookmarks, history, and clear history |
| Tabs button | Open the tab cards, tab settings and recently closed pages |
| Long-press a tab card | Choose a colour group or put the tab to sleep |
| Back button | Close Find on Page; otherwise go back in the page |

---

## 🛠️ Page tools in detail

| Tool | Where | Notes |
| --- | --- | --- |
| Find on Page | Menu | `findAllAsync`, match ordinal and total shown, empty query clears matches |
| Desktop site | Menu switch | Saved per host; other hosts keep the mobile user agent |
| Page zoom | Menu `−` / `+` | Saved per host; 100% removes the host entry |
| Kitten Safe View | Menu | Fetches at most 5 MiB, refuses HTTPS to HTTP redirects, runs no scripts and loads no images |
| Privacy report | Shield icon | Per-site toggles plus aggregate counts for the last 30 days |
| Clear cookies and cache | Settings | Removes cookies, web storage, cache, form data, HTTP auth and history |

---

## 🔐 Security, privacy and limits

- 🚫 No telemetry, no account, no ad or affiliate code, no analytics endpoint.
- 🧩 The WebView exposes no JavaScript bridge to the app; `javascript:`, `file:`, `content:` and `data:` addresses are refused.
- 📁 File and content access are off; mixed content is blocked; Safe Browsing is on; media needs a user gesture; geolocation is off.
- 🛡️ Shields remove tracking parameters (`utm_*`, `fbclid`, `gclid`, and more) and block third-party cookies.
- 🔒 HTTPS-Only fallback applies to one host during the current session only.
- 📊 The 30-day report stores tracker domains and counts only; it contains no visited URLs.
- 🔐 Intents from other apps accept `http` and `https` links only; the reader activity is not exported.
- 🧾 The filter list (`assets/shields_list.txt`) is bundled and curated: 97 rules, no download, unknown options dropped, regex and procedural selectors ignored.
- 🔍 Script blocking is per site and applies to pages and links; it does not reach subframes or every server redirect.
- 🎨 Cosmetic hiding runs once per page; elements added later by a page are not hidden again.
- 📥 Downloads use the Android DownloadManager; pause and resume are not offered because it has no such call.
- 🔑 The release keystore and its passwords stay out of Git (`android/keystore/`, `android/keystore.properties`).
- 📄 Report a vulnerability with `SECURITY.md` in the repository root.

---

## 📁 Project structure

```text
android/
├── app/
│   ├── build.gradle                 # App id, version 1.0.0, signing config hook
│   └── src/
│       ├── main/
│       │   ├── AndroidManifest.xml
│       │   ├── assets/
│       │   │   ├── shields_list.txt     # Bundled Adblock Plus rules
│       │   │   └── licenses/Geist-OFL.txt
│       │   ├── java/org/openkitten/browser/
│       │   │   ├── BrowserActivity.kt   # UI, tabs, dialogs, WebView wiring
│       │   │   ├── BrowserState.kt      # Preferences, session, per-site desktop and zoom
│       │   │   ├── Navigation.kt        # URL policy, search engines, clean-up, download names
│       │   │   ├── ShieldRules.kt       # Filter engine (ABP subset + cosmetic)
│       │   │   ├── SiteShields.kt       # Per-site shield and script state
│       │   │   ├── ProtectionReport.kt  # 30-day tracker counters
│       │   │   ├── Bookmarks.kt
│       │   │   ├── ReadingPage.kt       # Safe View fetch and text extraction
│       │   │   ├── ReaderActivity.kt    # Safe View screen
│       │   │   └── StudioStyle.kt       # Palette, panels, buttons, icons
│       │   └── res/                     # Strings (EN/FR), fonts, icons, styles
│       └── test/                        # JUnit tests: navigation, shields, reading
├── gradle/wrapper/                  # Gradle wrapper
├── build.gradle
├── settings.gradle
├── .gitignore                       # Ignores build/, .gradle/, keystore/, keystore.properties
└── README.md
```

---

## 🧪 Development

```bash
./gradlew.bat :app:testDebugUnitTest   # 22 unit tests
./gradlew.bat :app:lintDebug           # Android lint, 0 errors
./gradlew.bat :app:assembleDebug       # debug APK
./gradlew.bat :app:assembleRelease     # release APK, signed with local keystore
```

Unit tests cover URL and search-engine resolution, download file names, the
desktop user agent, the filter engine, per-site shield state and Safe View
reading extraction. There is no Android CI job yet; the Windows workflow in
`.github/workflows/windows.yml` covers the Rust browser only.

### Release signing

The release APK is signed with a local keystore that is not committed. Create
`android/keystore.properties` with `storeFile`, `storePassword`, `keyAlias` and
`keyPassword`, put the keystore under `android/keystore/` (both are ignored by
git), then run `./gradlew.bat :app:assembleRelease`. Without that file the
release build stays unsigned; the debug build is unchanged. Keep a backup of
the keystore and its passwords: Android only accepts updates signed with the
same key.

---

## 📜 License

Open Kitten for Android is distributed under the MIT License (see `LICENSE`
in the repository root). Third-party components keep their own licenses; see
`THIRD_PARTY_NOTICES.md` in the repository root. The Geist fonts are bundled
under the SIL Open Font License (`app/src/main/assets/licenses/Geist-OFL.txt`).

---

Made with 🐱 by **KittenCode x eldex0**.
