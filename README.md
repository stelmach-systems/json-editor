![JSON Editor · macOS 15+ · Apple Silicon](docs/assets/banner.svg)

**English** · [Polski](docs/i18n/README.pl.md) · [Deutsch](docs/i18n/README.de.md) · [Español](docs/i18n/README.es.md) · [Italiano](docs/i18n/README.it.md) · [Français](docs/i18n/README.fr.md) · [Português](docs/i18n/README.pt-BR.md) · [Українська](docs/i18n/README.uk.md) · [日本語](docs/i18n/README.ja.md) · [简体中文](docs/i18n/README.zh-CN.md) · [한국어](docs/i18n/README.ko.md)

# JSON Editor

Find a value in a tree, edit it in place and see exactly what changed in the source. JSON Editor is a local macOS app for working with API responses, configuration files and large data exports.

The Rust index points into the original text. Change a single boolean and the surrounding document keeps its spelling, from a 16-digit ID to the trailing zero in `2.370`. You can even inspect two keys with the same name.

**Development preview · 0.1.5**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](LICENSE)

**[Download for Apple Silicon · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.5/JSON-Editor-0.1.5-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

Open the DMG and drag JSON Editor to Applications. Use About to check for future updates.

[Run from source](#start) · [Try it](#orbit) · [Tools](#tools) · [Large files](#size) · [Shortcuts](#keys) · [Development](#dev) · [FAQ](#faq)

> This development preview is ad hoc signed and has not been notarized by Apple. macOS may block the first launch. Keep a backup of important files. Testing on macOS 15 and M4 hardware is still pending. The app interface is available in English and Polish, with light, dark and system themes. The images below illustrate the workflow.

![Illustration of the text and tree panes pointing to the same field in orbit.json](docs/assets/editor.svg)

<a id="start"></a>

## Run from source

On an Apple Silicon Mac with macOS 15 or later, install Xcode Command Line Tools (`xcode-select --install`), stable [Rust](https://rustup.rs/) and [Node.js](https://nodejs.org/) 22.13+ with npm. Git and a terminal are enough for the remaining steps.

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

**Open a document** with ⌘O or drop it onto the window. Hover over a toolbar icon for a hint. Use ⌘K to discover commands.

**For Finder and Quick Look**, install Xcode and stop the development server with Control‑C. From `app/`, build the local app with its Swift extension.

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## Try it

1. Open [orbit.json](examples/orbit.json) with ⌘O. In the tree, expand `probes` and select the second object, Europa.
2. Press ⌘P, paste `$.probes[1].online` and choose the match. The tree opens its parents and the source highlights `false`.
3. Change the value to `true` in the tree. Check that `9007199254740993` and `2.370` are intact. Copy the path as JSON Pointer, JSONPath, jq or JavaScript (`data.probes[1].online`).

![Three paths to Europa’s online flag after editing](docs/assets/paths.svg)

4. Undo with ⌘Z. Open [orbit-next.json](examples/orbit-next.json) in another tab. Press ⌘D, choose the two tabs and select **Data**. Expect one changed boolean. Switch to **Lines** to inspect whitespace too. Use the arrow to apply one change to an editable tab.

![Data comparison of the two examples showing just one changed value](docs/assets/compare.svg)

<a id="tools"></a>

## Tools

### Edit the source and the tree

- Fold long sections, use multiple cursors, jump from a diagnostic to the error and preview repairs before applying them. Ambiguous input can still need a manual fix.
- Rename, move, duplicate or change the type of a node. Select siblings together, sort an array by a field, or remove direct `null` values from one container.
- Format or minify a selected value in the text editor. Search with a regular expression and preview replacements in keys, values or the current selection.

### Explore an unfamiliar response

Press F6 to move between the editor and tree. Use arrows to navigate, Enter to edit a value or toggle a branch, F2 to rename a key and Shift+F10 to open the context menu. In ⌘P, try `$.probes[::-1].name` for reverse order or `$.probes[?(@.online == true && @.name)].name` to combine conditions.

Filter the tree without losing ancestor context or array indices. Bookmark a path, navigate the minimap or look up the largest branches in statistics. Try `$.probes[*].name` in ⌘P or `.probes[] | select(.online) | .name` with the system jq in Tools. The first example returns both names. The second selects only Io in the original file.

Open an array of objects as a table. Filter and sort columns, jump back to a source row or export CSV in the displayed order. The table shows up to 256 columns and 100 rows per page.

### Validate, inspect and generate

Choose a local JSON Schema, use one of four bundled schemas, or explicitly download a schema from the searchable [SchemaStore catalog](app/src-tauri/schemas/README.md). Follow validation errors to the field and see descriptions, enum choices and defaults while typing. For local schemas, validation and suggestions follow relative `$ref` links like `types/address.json#/$defs/City` under the selected folder. The limit is 32 files and 8 MiB total. References never trigger downloads.

Inspect Unix timestamps, colors, Base64 and JWT payloads locally. JWT decoding does not verify signatures. Open escaped JSON inside a string, edit it and write it back. Generate a schema, TypeScript definitions or Swift Codable models from an example and review the inferred types.

### Choose a format

| Input | Workflow |
| --- | --- |
| JSON | Strict syntax, duplicate-key diagnostics, source and tree editing |
| JSONC / JSON5 | Comments and trailing commas in JSONC, additional syntax such as single quotes and unquoted keys in JSON5 |
| JSON Lines / NDJSON | One JSON value per line. Blank lines and a BOM are errors |
| YAML / TOML / XML | Edit the original text with syntax checks and a read-only tree. Convert to JSON in a new tab |
| CSV / YAML | Import and export. Conversions and model generators accept up to 10 MiB |

Import an HTTP(S) GET from a URL or a supported curl command. The importer parses the command without launching a shell. Custom headers require HTTPS and disable redirect following.

### Review and recover

In ⌘D, focus the list and use ↑ or ↓ to select a difference. Enter opens it. ⌥← and ⌥→ apply it to the left or right tab. Review before saving. For large changes, Lines may compare by position and displays a notice. A line or incoming value can be up to 64 MiB, subject to the target editor limit.

Atomic saves check for external edits and preserve line endings and the BOM. Compare tabs, the file on disk, a local Git HEAD or up to 100 distinct saved versions per file. Restoring a snapshot changes the editor buffer. Press ⌘S to write it to disk. Git integration reads the local repository without staging or committing files.

The editor saves drafts while you type. If a draft is damaged, it tries to recover that tab from the previous local session snapshot. Check the recovery notice and review the restored text before saving.

<a id="size"></a>

## Large files

| Document | What opens |
| --- | --- |
| Up to 20 MiB | CodeMirror and the tree side by side, except for the long-line case below |
| Over 20 MiB, or over 10 MiB with a line longer than 1 MiB | Tree first, with native JSON editing and a virtualized text preview |
| Over 1,000,000,000 bytes | Read-only UTF‑8 pages of 64 KiB, without building the full tree |

In a single release-mode run on an Apple M5 with macOS 27.0.1, the Rust parser indexed **5,333,331 nodes in 159.39 ms** for a 99 MiB formatted file. This measures parsing and node indexing only. Disk I/O, rendering and time to interaction are separate. See [measurements](SPEC.md) and [the benchmark script](scripts/bench-macos.sh).

For trees with millions of rows, use the depth selector beside the filter. The editor records one position every 512 rows and reconstructs the visible rows as you scroll.

<a id="local"></a>

## Privacy and local data

No account or telemetry. Opening a local JSON file and editing it works offline. Network actions include URL import, downloading a selected schema, following an external link and manual update checks. The DMG build checks a project-signed manifest on GitHub. Downloading and installing each require a separate click. Source builds without the verification key compare version and build numbers only.

Drafts, recent paths and version history can contain the original data. Treat `~/Library/Application Support/com.stelmachsystems.jsoneditor/` as sensitive. The app adds no encryption to those copies. Use synthetic data when reporting a bug.

<a id="keys"></a>

## Shortcuts

| Shortcut | Action |
| --- | --- |
| <kbd>⌘K</kbd> | Command palette |
| <kbd>⌘P</kbd> | Find a path or run a JSONPath query |
| <kbd>⌘D</kbd> | Compare versions |
| <kbd>⌘F / ⇧⌘H</kbd> | Find / preview replacements |
| <kbd>⇧⌘F</kbd> | Format |
| <kbd>⇧⌘I</kbd> | Inspect a value |
| <kbd>⇧⌘O</kbd> | Organize an object or array |
| <kbd>⇧⌘B</kbd> | Toggle a bookmark |
| <kbd>⌘[ / ⌘]</kbd> | Previous / next location |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | Toggle text / tree |

<a id="dev"></a>

## Development

[jsoncore](crates/jsoncore) builds an index of byte ranges. [Tauri 2](app/src-tauri) manages documents, edits, file access and local snapshots. [React, TypeScript and CodeMirror 6](app/src) render the workspace. [Quick Look](app/quicklook) uses the Rust index through a Swift bridge.

After `npm ci` in `app/`, run these checks from the repository root with Xcode, Python 3 and the system OpenSSL available.

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
(cd app && npm test && npm run build)
python3 scripts/check-docs.py
python3 -B scripts/test_release_macos.py
scripts/test-quicklook.sh
```

For the keyboard regression test, start `npm run dev` in `app/` and open `/tests/compare.html` on the local server. The page renders the comparison panel with simulated document responses and checks focus and arrow navigation after two merges.

<a id="faq"></a>

## FAQ

**Where is the app after the local build?**

Copy `target/release/bundle/macos/JSON Editor.app` to `/Applications` and launch it once. In Finder, select a JSON file up to 10 MiB and press Space. Expand the preview with the disclosure arrows. Drag a file from Finder onto the app icon in the Dock to open it. Run `scripts/check-install-macos.sh` to inspect the installed copy.

**Can I download an installer or use automatic updates?**

For the first installation, open the DMG and drag **JSON Editor** to **Applications**. Launch the installed copy. Older builds through 0.1.0 require this one-time manual installation. No compiler is needed.

For subsequent releases choose **About → Check for updates → Download**. Save changes, then choose **Install and restart**. The app verifies the signature and package digest, keeps the previous app in `~/Library/Application Support/com.stelmachsystems.jsoneditor/Rollback/JSON-Editor-previous.zip` and restores it if macOS refuses the launch request. A crash after launch requires manual recovery. The installer needs write access to `/Applications` or `~/Applications`. If Gatekeeper blocks a preview, wait for a notarized build or inspect and build the source yourself. [Packaging notes in Polish](RELEASE.md) cover the optional release tools.

**What should I double-check?**

JSONPath implements a subset of the syntax. Queries that exceed one million stored items in a step stop with a warning. Comparison shows 200 differences per page and switches to Lines for syntax errors or duplicate keys. Schema hints omit integers outside the safe JavaScript range. External transformations such as jq can round numbers. Check large identifiers before exporting.

## Project and license

[Contributing](CONTRIBUTING.md) · [Roadmap](ROADMAP.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md) · [PL · Instrukcja](docs/GUIDE.pl.md) · [PL · Funkcje i testy](SPEC.md)

[MIT](LICENSE) © 2026 stelmach-systems · [SchemaStore](app/src-tauri/schemas/README.md) · [Apache-2.0](app/src-tauri/schemas/LICENSE)
