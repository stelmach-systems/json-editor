# Changelog

## 0.1.5 · Reliable comparison, import and search

- Switch to line comparison for invalid documents and duplicate keys. Preserve keyboard focus after merging and show missing final newlines. Handle CR, LF and CRLF.
- Keep quoted empty records in single-column CSV. Stream wildcard field lookups across wide arrays and stop oversized JSONPath queries before exporting partial results.
- Reject signed array indices in JSON Pointer. Compare arbitrarily long decimal exponents without rounding or overflowing.
- Avoid unsafe integer suggestions and repeated property names in JSON Schema completion. Honor boolean enum and const restrictions. Localize the CodeMirror Find panel in Polish.
- Update through **About** on Apple Silicon. This development preview uses an ad hoc signature and has no Apple notarization.

## 0.1.4 · Queries, comparison and keyboard navigation

- Select multiple fields and indices, use stepped or reversed slices, and combine JSONPath filter conditions.
- Follow relative JSON Schema references in local folders for validation and completion. Support tuple hints, required field ranking and nullable values.
- Page through structural and line differences. Merge a line or value using revision checks and undo. Reuse line indexes and sparse array positions in large files.
- Navigate the tree with F6 and arrow keys. Use the context menu and comparison panel from the keyboard. Improve dialog focus, result announcements and tooltip descriptions.
- See [measurements on 503 MB and 997 MB datasets](SPEC.md#próby-z-dużymi-dokumentami-przed-014). This development preview has no Apple notarization.

## 0.1.3 · Large documents

- Expand trees by depth using checkpoints every 512 rows. Manual expansion and filters use compact row positions.
- Speed up duplicate key checks, tree filters and cursor navigation in long Unicode lines. Skip obsolete scroll requests and reject pages for an outdated document revision.
- Read previous versions and compare file contents in chunks. Detect files that grow or shrink during loading.
- See the [native measurements](SPEC.md#duże-dokumenty-w-013) and [benchmark script](scripts/bench-tree.sh). The existing document size thresholds are unchanged.

## 0.1.2 · Session recovery and safer saves

- Save drafts during continuous typing and serialize writes so a slow checkpoint cannot overwrite a newer one.
- Check draft content at startup. Recover from the previous snapshot, preserve healthy tabs and report skipped tabs. Keep damaged snapshots for manual recovery.
- Stage new files privately, preserve existing file modes and refuse to replace dangling symlinks. Write history entries atomically and distinguish history failures from failed document saves.
- Update from 0.1.1 in **About** or download the Apple Silicon DMG. This development preview has no Apple notarization.

## 0.1.1 · GitHub development preview

- Install the first DMG by dragging JSON Editor into Applications. Apple Silicon and macOS 15+ are required. The preview has no Apple notarization.
- Check for future releases on demand, read the release notes, download the verified DMG and choose when to restart.
- Save edits before installation. The app backs up the previous bundle and reverses the swap if the launch request fails.
- Source builds retain the version and build comparison and link to GitHub Releases.

## 0.1.0 · Development preview

Source preview for Apple Silicon and macOS 15+. This describes the current code, without implying a published binary release.

- Edit JSON in synchronized text and tree views with path navigation, filtered search, bookmarks, repair previews and undo.
- Inspect arrays as tables, validate with JSON Schema, run queries, import data and generate models.
- Compare documents, local snapshots and Git HEAD side by side. Apply individual changes or restore a saved version.
- Switch to tree editing for large JSON and paged reading for files over 1 GB.
- Open files through Finder and the Dock. Build the optional Quick Look extension for expandable previews.
- Compare the installed version and build number with GitHub on demand. See whether the local build is newer, older or the same. The check never downloads an installer.
- Use English or Polish with light, dark and system themes.

See [known limits](README.md#faq) and the [roadmap](ROADMAP.md).
