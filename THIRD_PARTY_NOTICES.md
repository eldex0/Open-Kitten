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
- Kitten Search domain catalogue: [NetAPI Top 1 Million Websites](https://netapi.com/top-1-mln-websites/),
  © NetAPI / CodeRockers LTD, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
  Retrieved 2026-12-02 and reduced to the first 10,250 unique valid domains in
  ranking order. The distributed file omits rank numbers and contains domain
  names only. SHA-256: `9b0de38f1e278579ff5a77bd4ae12ad541406e80f116923ae977d194a512a90b`.

No third-party component is relicensed by the Open Kitten project.
