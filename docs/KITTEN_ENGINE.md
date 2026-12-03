# Kitten Engine 2.0 contract

Kitten Engine 2.0 has one rendering path and one reduced reading path.

## Modern Web mode (default)

The content view embeds the evergreen Microsoft Edge WebView2 Chromium runtime:
modern HTML/CSS, JavaScript, WebAssembly, cookies, Web storage, media, forms,
printing, downloads and Chromium developer tools. Open Kitten owns everything
around it: tabs, address bar, shields, bookmarks, history, downloads, private
windows, session and the local URL/tracker policy.

## Kitten Safe View (`Ctrl+E` or the settings toggle)

1. The navigation is cancelled and the URL is fetched on a worker thread with a
   30 s timeout, a 5 MiB body cap, a 10-redirect budget and an HTTPS→HTTP
   downgrade refusal.
2. `kitten-engine` parses the document (bounded to 50 000 nodes and depth 256)
   and strips tracking parameters through `kitten-security-core`.
3. `reader_html` re-emits only reader-safe markup: headings, paragraphs, lists,
   quotes, code blocks, tables and links. `<script>`, `<style>`, `<iframe>`,
   `<object>`, `<svg>` and remote images are dropped; `javascript:` links
   degrade to text; images become alternative text; relative links are resolved
   against the final URL.
4. JavaScript is disabled in the WebView2 settings before the static document is
   rendered, so the page cannot run anything even if markup slipped through.

`kitten-engine`'s CSS parser and layout modules are still covered by tests but
are not used by the shipped reader, which emits HTML instead of painting
fragments. The standalone `open-kitten.exe --engine` window paints a static
preview of the internal home page with those modules. It uses no WebView2
controller and has no page interaction. `--engine-render=<png>` exports a
compressed preview without opening a window.

## Boundary

Safe View is a reduced reading mode, not a security boundary: it runs in the
same browser process and relies on the re-emitter never producing active
content plus JavaScript being switched off. Modern Web mode inherits Chromium's
multiprocess sandbox and the WebView2 update cadence.

## Strict mode

Shields block requests to known tracking hosts before they leave the browser and
refuse HTTPS→HTTP redirects. Strict mode is on by default; the shields button
turns it off for the session and the choice is persisted.

## Version policy

Patch releases preserve both modes and fix defects. Changes to process
isolation, profile persistence or scripting require a security review.
