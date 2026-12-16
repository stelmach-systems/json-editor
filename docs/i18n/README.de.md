![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · [Polski](../../docs/i18n/README.pl.md) · **Deutsch** · [Español](../../docs/i18n/README.es.md) · [Italiano](../../docs/i18n/README.it.md) · [Français](../../docs/i18n/README.fr.md) · [Português](../../docs/i18n/README.pt-BR.md) · [Українська](../../docs/i18n/README.uk.md) · [日本語](../../docs/i18n/README.ja.md) · [简体中文](../../docs/i18n/README.zh-CN.md) · [한국어](../../docs/i18n/README.ko.md)

# JSON Editor

JSON Editor ist ein lokaler macOS-Editor für API-Antworten, Konfigurationen und Datenexporte. Wähle einen Wert im Baum und bearbeite ihn direkt. Der Rust-Index verweist auf den Originaltext. Benachbarte Zahlen, doppelte Schlüssel und die Reihenfolge bleiben bei dieser Änderung erhalten.

**Entwicklungsversion · 0.1.5**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[Für Apple Silicon herunterladen · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.5/JSON-Editor-0.1.5-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

Öffne das DMG und ziehe JSON Editor in Programme. Updates findest du unter „About“. Ohne Apple-Notarisierung kann macOS den Start blockieren.

[Start](#start) · [Ausprobieren](#orbit) · [Werkzeuge](#tools) · [Große Dateien](#size) · [Tastenkürzel](#keys) · [Entwicklung](#dev) · [FAQ](#faq)

> Vorschau als Quellcode auf GitHub. Sichere wichtige Dateien vor dem Bearbeiten. Tests auf M4 und macOS 15 stehen noch aus. Die Oberfläche ist auf Englisch und Polnisch verfügbar, mit hellem, dunklem oder systemabhängigem Design.

![Dasselbe Feld im Quelltext und im Baum](../../docs/assets/editor.svg)

<a id="start"></a>

## Start

Auf einem Mac mit Apple Silicon und macOS 15 oder neuer brauchst du folgende Werkzeuge.

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs/) · stable
- [Node.js](https://nodejs.org/) 22.13+ · npm

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

Öffne Dateien mit ⌘O oder ziehe sie in das Fenster. Für Quick Look installiere Xcode, beende den Entwicklungsserver mit Control‑C und führe diese Befehle in `app/` aus.

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## Ausprobieren

1. Öffne [orbit.json](../../examples/orbit.json) und klappe `probes` auf. Der zweite Eintrag heißt Europa.
2. Suche mit ⌘P nach `$.probes[1].online`. Der Baum öffnet den Zweig und der Text markiert `false`.
3. Ändere den Wert in `true`. Prüfe `9007199254740993` und `2.370`. Kopiere den Pfad als JSONPath, JSON Pointer, jq oder JavaScript.

![Drei Pfade zum Feld online](../../docs/assets/paths.svg)

4. Mach die Änderung mit ⌘Z rückgängig. Öffne [orbit-next.json](../../examples/orbit-next.json) und wähle mit ⌘D beide Tabs. **Data** zeigt einen Unterschied, **Lines** auch Änderungen an Leerzeichen. Der Pfeil übernimmt eine einzelne Änderung.

![Genau ein geänderter Wert](../../docs/assets/compare.svg)

<a id="tools"></a>

## Werkzeuge

**Bearbeiten.** Wechsle zwischen Text und Baum. Verschiebe oder dupliziere Felder, sortiere Arrays und prüfe Reparaturen oder Ersetzungen vor dem Anwenden. Formatiere oder minimiere eine Auswahl.

**Untersuchen.** Filtere den Baum, setze Lesezeichen und suche mit `$.probes[*].name`. JSONPath wird teilweise unterstützt. Nutze das lokale jq oder filtere eine Tabelle und exportiere die sichtbare Reihenfolge als CSV.

**Prüfen.** Verwende ein lokales JSON Schema, eines von vier integrierten Schemas oder wähle einen Download aus SchemaStore. Lokale Verweise können JSON-Dateien im Schemaordner und seinen Unterordnern öffnen. Erzeuge TypeScript oder Swift Codable und prüfe die abgeleiteten Typen.

**Formate.** JSON, JSONC, JSON5 und JSON Lines haben eigene Regeln. Bearbeite YAML, TOML und XML im Text mit schreibgeschütztem Baum. Eingebettetes JSON, Zeitstempel und Base64 lassen sich lokal untersuchen.

**Versionen.** Vergleiche Tabs, Datei, Git HEAD oder bis zu 100 lokale Speicherstände. Erst ⌘S schreibt eine wiederhergestellte Version auf die Festplatte. Der Datenvergleich zeigt bis zu 200 Unterschiede pro Seite.

Der Editor speichert Entwürfe während der Eingabe. Bei einem beschädigten Entwurf versucht er, den Tab aus der vorherigen lokalen Sitzungskopie wiederherzustellen. Prüfe den Hinweis und den wiederhergestellten Text vor dem Speichern.

<a id="size"></a>

## Große Dateien

Bis 20 MiB öffnen sich Text und Baum. Darüber oder ab mehr als 10 MiB mit einer Zeile über 1 MiB steht die Baumbearbeitung im Vordergrund. Über 1 000 000 000 Bytes gibt es nur eine Leseansicht mit 64-KiB-Seiten. Die Messung erfasst ausschließlich Parser und Index.

[jsonbench](../../scripts/bench-macos.sh) · Apple M5 · macOS 27.0.1 · 99 MiB · 5 333 331 nodes · 159.39 ms (Rust parser + index, n = 1)

Bei Millionen von Zeilen lässt sich die Tiefe neben dem Filter wählen. Der Editor merkt sich jede 512. Position und rekonstruiert beim Scrollen die sichtbaren Zeilen.

<a id="local"></a>

## Datenschutz

Kein Konto, keine Telemetrie. Entwürfe und Verlauf können vollständige Inhalte enthalten. Netzwerkzugriffe erfolgen auf Wunsch, etwa für URL-Import oder Schemas. Die manuelle Updateprüfung vergleicht die Versions- und Buildnummer mit den Angaben im Branch `main` auf GitHub. Sie lädt kein Installationspaket herunter.

<a id="keys"></a>

## Tastenkürzel

| Kürzel | Aktion |
| --- | --- |
| <kbd>⌘K</kbd> | Befehlspalette |
| <kbd>⌘P</kbd> | Pfad suchen |
| <kbd>⌘D</kbd> | Vergleichen |
| <kbd>⌘F / ⇧⌘H</kbd> | Suchen / Ersetzen |
| <kbd>⇧⌘F</kbd> | Formatieren |
| <kbd>⇧⌘I</kbd> | Wert untersuchen |
| <kbd>⇧⌘O</kbd> | Sortieren |
| <kbd>⇧⌘B</kbd> | Lesezeichen |
| <kbd>⌘[ / ⌘]</kbd> | Zurück / vor |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | Text / Baum |

<a id="dev"></a>

## Entwicklung

Nach `npm ci` in `app/` die Tests im Stammverzeichnis mit Xcode, Python 3 und OpenSSL ausführen.

[jsoncore](../../crates/jsoncore) · [Tauri 2](../../app/src-tauri) · [React / TypeScript / CodeMirror 6](../../app/src) · [Quick Look](../../app/quicklook)

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
(cd app && npm test && npm run build)
python3 scripts/check-docs.py
python3 -B scripts/test_release_macos.py
scripts/test-quicklook.sh
```

<a id="faq"></a>

## FAQ

**Wie verwende ich Quick Look?** Kopiere `target/release/bundle/macos/JSON Editor.app` nach `/Applications` und starte die App einmal. Markiere im Finder eine JSON-Datei bis 10 MiB und drücke die Leertaste. Zum Bearbeiten ziehe sie auf das Symbol im Dock.

## Projekt und Lizenz

[Mitwirken](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
