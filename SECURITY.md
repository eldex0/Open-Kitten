# Security Policy

Open Kitten is a Rust-based browser for Windows. Standard browsing uses the
Microsoft Edge WebView2 Evergreen Runtime and its Chromium sandbox. Keep Windows
and the WebView2 runtime up to date to receive their security fixes.

Kitten Safe View is a reduced reading mode. It accepts HTTP and HTTPS, limits
page downloads to 5 MiB, and renders pages with remote scripts disabled. Its
networking, parsing and rendering run inside the Open Kitten process. Tracking
protection blocks known tracker hosts and removes common tracking parameters.

## Reporting a Vulnerability

If you find a potential security issue, [open a GitHub issue](https://github.com/eldex0/Open-Kitten/issues/new)
with a brief, non-sensitive description and ask for a private reporting channel.
Share the technical details privately once a maintainer provides that channel.

Include the Open Kitten version, Windows version, affected feature, observed
behavior, expected behavior, and steps to reproduce the issue with test data.
Keep exploit details, credentials, cookies, browser profiles, and browsing
history out of the public issue.
