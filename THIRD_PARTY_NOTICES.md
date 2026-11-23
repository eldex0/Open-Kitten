# Third-party components

Open Kitten source is licensed under GPL-3.0-or-later. Distributed builds also
contain or use third-party components under their own terms.

- Microsoft Edge WebView2 SDK and Runtime: see `third_party/webview2/LICENSE.txt`
  and `third_party/webview2/NOTICE.txt`.
- Rust crates (linked into the shell):
  - `windows-webview`, `windows-window`, `windows-core`, `windows-result`,
    `windows-strings`, `windows-link` (MIT OR Apache-2.0)
  - `ureq` and `native-tls` (MIT OR Apache-2.0)
  - `serde` and `serde_json` (MIT OR Apache-2.0)
  - `url`, `idna`, `icu_*` (MIT OR Apache-2.0)
- Qt 6: used only by the legacy C++/Qt shell, under the applicable Qt
  open-source licensing terms.
- TypeScript and Node.js build tooling: used only by the legacy WebUI build.

No third-party component is relicensed by the Open Kitten project.
