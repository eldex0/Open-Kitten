# Open Kitten for Android

Open Kitten uses the system Android WebView and requires Android 8.0 or
later. Its mobile interface follows Safari's layout: the page fills the
screen, a floating bar at the bottom holds the rounded address pill and the
back, forward, share, bookmarks and tabs buttons, the start page shows a
Favorites grid, and the tab switcher shows cards. It uses the KittenBot Studio
palette and Geist type. The address bar opens web addresses and sends search
queries to the chosen search engine (DuckDuckGo, Google, Bing or Ecosia;
DuckDuckGo by default).
The app supports up to eight tabs, restores their addresses and groups, and
stores bookmarks and browsing history locally. Android can open HTTP and HTTPS
links in the app, and the system download manager handles HTTP and HTTPS
downloads that are available without signing in.

## Brave model

Shields follow the Windows model. A bundled filter list
(`assets/shields_list.txt`, Adblock Plus syntax) drives blocking and element
hiding: network rules block ads and trackers in `shouldInterceptRequest`, and
cosmetic rules hide page elements through a stylesheet injected once per page.
Rules with an unknown option are dropped, never widened; regular expressions
and procedural selectors are ignored. The cat shield opens a privacy report for
the current page and aggregate block counts for the last 30 days; the aggregate
is stored locally by tracker domain and contains no visited URLs. Shields and
script blocking can be set per site and are saved in the preferences; the
global switch sits in the same panel.

HTTPS-Only is on by default. Typed addresses, bookmarks, history entries and
link clicks over HTTP are upgraded to HTTPS first. When an upgraded load fails,
a dialog offers the plain HTTP version for that host during the session only.
The switch sits at the top of the browser menu.

Tabs offer grid and list layouts, colour groups (long-press a tab to choose a
group; tap a group chip to fold or unfold it), recently closed pages, and
controls for startup restoration and opening external links. At most four
renderers stay alive: the least recently used inactive tabs go to sleep and
reload from their address when selected again. Long-press a tab to put it to
sleep by hand.

The browser menu also offers Find on Page (highlighted matches, count,
previous and next buttons, shown above the dock), a per-site desktop version
switch that sends the desktop Chrome user agent, and a per-site text zoom from
50% to 200% in 10% steps. Desktop and zoom choices are saved per host. The
address field opens the keyboard after the finger lifts, so the rising dock
does not take the focus away from the field.

A Settings panel at the end of the menu gathers the app options: HTTPS-Only,
the search engine, the global shields switch, a button that clears cookies,
site data, the cache and the browsing history, the tab settings, and the app
version with the Android WebView version.

Shields also remove known tracking parameters and block third-party cookies.
Android's Kitten Safe View fetches up to 5 MiB of HTML and displays readable
text in native controls without running page scripts or loading images and
other subresources. The Windows local search index is desktop-only.

Downloads use the Android DownloadManager. Pause and resume are not offered
because DownloadManager has no pause or resume call.

## Release signing

The release APK is signed with a local keystore that is not committed. Create
`android/keystore.properties` with `storeFile`, `storePassword`, `keyAlias` and
`keyPassword`, put the keystore under `android/keystore/` (both are ignored by
git), then run `./gradlew.bat :app:assembleRelease`. Without that file the
release build stays unsigned; the debug build is unchanged. Keep a backup of
the keystore and its passwords: Android only accepts updates signed with the
same key.

## Build and test

Install JDK 17 and Android SDK Platform 35. Set `JAVA_HOME` to the JDK directory
and `ANDROID_HOME` to the Android SDK directory. From this directory on Windows,
run:

```powershell
.\gradlew.bat :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

Use `sh ./gradlew` on macOS and Linux. The build produces a debug-signed APK at
`app/build/outputs/apk/debug/app-debug.apk`. To install it on a connected Android
device with USB debugging enabled, run:

```powershell
adb install -r app/build/outputs/apk/debug/app-debug.apk
```
