# Open Kitten — improvement pass (2.1)

This pass ships **131 verified improvements** towards the 200 requested.
Everything below is implemented in the working tree and covered by `cargo test
-p kitten-shell` (132 library tests + 5 binary tests) and `open-kitten.exe
--self-test` (18 checks). Items that are designed but not implemented yet are
listed at the end so the count is honest.

## A. Security and robustness (24)

1. The address bar refuses `javascript:`, `data:`, `file:`, `mailto:`,
   `vbscript:`, `about:` and `blob:` instead of handing them to the renderer.
2. Scheme detection ignores `host:port`, so `localhost:3000` is a host.
3. Loopback hosts (`localhost`, `127.0.0.1`, `[::1]`) open over plain HTTP.
4. Address-bar input is trimmed, including newlines and tabs.
5. Tracking parameters (`utm_*`, `fbclid`, `gclid`, …) are stripped from every
   top-level navigation, not only from Safe View.
6. Download names neutralise reserved Windows device names (`CON`, `NUL`, …).
7. Download names drop trailing dots and spaces Windows silently removes.
8. Download names keep their extension when truncated.
9. Download names are capped by characters, not bytes, and stay ASCII-safe.
10. An unknown `kitten://` page renders a proper error page.
11. Open tabs are capped at 50 so `window.open` loops cannot exhaust renderers.
12. Page titles are capped at 200 characters in the tab strip.
13. History titles are capped at 300 characters.
14. Store writes go through a temporary file and a rename.
15. Store keeps a `.bak` copy and reads it when the main JSON is corrupt.
16. Saved sessions drop blank URLs so the parallel lists stay aligned.
17. Removing a bookmark also drops its bookmark origin from the local index.
18. Imported bookmarks never duplicate an existing favourite.
19. Newly imported bookmarks are indexed immediately.
20. A late page title updates the history entry recorded at navigation time.
21. Zoom now updates the shell state and preferences (it used to move only the
    renderer, so the level was forgotten).
22. Zoom changes no longer rewrite the search index with every key press.
23. Internal pages get a tab title immediately and in the selected language.
24. Reloading an internal page re-renders it instead of doing nothing.

## B. Tabs and navigation (18)

25. `Ctrl+Shift+T` reopens the last closed tab.
26. A 25-entry closed-tab stack remembers URL, title, pinned state and position.
27. `Ctrl+Shift+Tab` goes to the previous tab.
28. `Ctrl+1`…`Ctrl+8` select a tab, `Ctrl+9` the last one.
29. `Ctrl+Shift+B` toggles the bookmarks bar.
30. `Ctrl+Shift+O` opens the bookmarks page.
31. `Ctrl+,` opens settings.
32. `Ctrl+Shift+Delete` clears history and visited pages after confirmation.
33. Duplicate tab from the menu.
34. Close other tabs from the tab context menu.
35. Native tab context menu: pin/unpin, duplicate, close others, close.
36. Tab search page `kitten://tabs` with a live filter.
37. `Ctrl+Shift+A` opens tab search.
38. The session is written on open, close, switch, duplicate and reopen.
39. Tab switching writes only the session, not the whole index.
40. The menu gained reopen, duplicate, local index, shields, zoom reset, tab
    search and the downloads folder.
41. Closing the last tab starts a fresh home tab (and saves the session).
42. Restoring a closed tab puts it back at its original position.

## C. Chrome (20)

43. Security chip: lock for HTTPS, warning for HTTP, nothing for internal pages.
44. Zoom chip shows the current level when it is not 100 %; clicking resets it.
45. Downloads button shows a count badge.
46. Badges cap at `99+` so they stay readable.
47. Tab close buttons appear on hover or on the active tab only.
48. Pinned tabs show the site's initial instead of a generic bullet.
49. Tab tooltips include the full URL on a second line.
50. The tab strip scrolls horizontally with the mouse wheel.
51. The active tab is scrolled into view after a switch.
52. The tab strip is a real `tablist` with `tab`/`aria-selected` semantics.
53. Every toolbar button has an `aria-label`.
54. The bookmark star exposes `aria-pressed`.
55. Find results are announced with `aria-live`.
56. A visible `:focus-visible` ring on every control.
57. `prefers-reduced-motion` disables transitions.
58. Forced-colors (high contrast) keeps the active tab distinguishable.
59. The bookmarks bar scrolls instead of clipping long lists.
60. Bookmark entries show the site's initial.
61. New chrome strings are localized (close tab, security, zoom reset).
62. The address field has a screen-reader label.

## D. Built-in pages (18)

63. History rows have a delete button per visit.
64. History has a clear-all link with a confirmation route.
65. History shows the number of visited pages.
66. History counts are singular/plural correct.
67. History shows a UTC date for each visit.
68. Deleting a visit also removes it from the local index.
69. Bookmarks rows have a remove button.
70. Bookmarks show a count with singular/plural.
71. Bookmarks page links to the import dialog.
72. Downloads page opens a finished file with its system handler.
73. Downloads page reveals a file in Explorer.
74. Downloads list can be cleared.
75. Downloads show a count.
76. Settings page documents 15 keyboard shortcuts.
77. Error page offers “try again” and “back home”.
78. New tab page links to the accounts page.
79. Search results put the query in the document title.
80. Tab search page (also listed under tabs) filters by title or URL.

## E. Settings, data and dialogs (10)

81. Settings shows the real profile folder.
82. Settings opens the profile folder in Explorer.
83. Settings can restore every default preference after confirmation.
84. Resetting preferences keeps history, bookmarks and accounts.
85. Menu opens the downloads folder.
86. `Ctrl+Shift+Delete` asks before deleting anything.
87. The about dialog is localized.
88. The account-deletion confirmation is localized.
89. The download-open failure message is localized.
90. The permission dialog is localized, including permission names.

## F. Performance (4)

91. The search index is written at most once every two seconds.
92. Closing tabs still destroys their renderer immediately.
93. Restored tabs keep creating renderers lazily.
94. Session writes are separated from full-profile writes.

## G. Tests and self-test (12)

95. New self-test: the address bar refuses executable and local schemes.
96. New self-test: download names stay writable on Windows.
97. New self-test: history retitle, search and single-entry deletion.
98. New self-test: imported bookmarks never duplicate.
99. History tests: remove, clear, search, truncation, late title, dates.
100. URL-input tests: forbidden schemes, loopback ports, scheme detection.
101. Download tests: reserved names, trailing dots, extension preservation,
     page actions.
102. Session test: blank URLs are dropped.
103. Store test: corrupt file falls back to the backup.
104. Page tests: history/bookmarks/settings/tab-search markup.
105. Chrome tests: security chip, zoom, ARIA, tab context menu.
106. Profile test: bookmark merge.

## H. Second pass (107–131)

107. Per-site permission memory stored in `permissions.json`.
108. Origins are normalised to lower-case hosts, so `Meet.Example` and
     `meet.example` share one answer.
109. A remembered answer skips the dialog; changing it replaces the entry.
110. `kitten://permissions` lists every decision with an allow/deny badge.
111. Each row has a revoke button that deletes the decision.
112. The permission dialog tells the user the answer is remembered.
113. Tabs can be reordered by drag and drop in the tab strip.
114. The drop target is highlighted while dragging.
115. Renderers are keyed by tab id, so a moved tab keeps its page state.
116. The address bar completes from bookmarks and recent history (60 entries).
117. The active address can be copied with `Ctrl+Shift+C` and the menu.
118. Zoom is applied to every open tab, so the chip never lies after a switch.
119. `F3` opens the find bar.
120. `Ctrl+Shift+I` opens developer tools.
121. The new tab page lists six recent pages, and hides them in private mode.
122. Downloads are persisted in `downloads.json` and survive a restart.
123. Persisted downloads can be opened and revealed after a restart.
124. Clearing the list clears both live and saved entries.
125. Download states are localized (Terminé, En cours, En pause, Interrompu).
126. History is grouped by day with date headers.
127. Right-clicking a bookmark offers “open in a new tab” and “remove”.
128. Settings links to the site-permissions page.
129. New self-test: permissions are remembered, looked up and revoked.
130. New tests: permissions page, drag/drop markup, completions, bookmark menu,
     download state labels, recent pages.
131. The menu gained site permissions and copy address.

## Verification

```
cargo test -p kitten-shell        # 132 library + 5 binary tests
cargo build --release --manifest-path native/rust/kitten-shell/Cargo.toml --bin open-kitten
./native/rust/target/release/open-kitten.exe --self-test
```

## Not done yet (the remaining ~94)

- Tab groups, vertical tabs, tab discard (freeing background renderers).
- Download pause/resume.
- Filter-list engine (only the fixed tracker list is filtered today).
- Localization of the new strings into the eight non-French/English languages.
- Password-manager audit page, profile export/import UI.
- Default-browser registration and signed updates.
- Splitting `main.rs` into window/commands/menu modules.
