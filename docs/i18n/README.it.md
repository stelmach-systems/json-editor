![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · [Polski](../../docs/i18n/README.pl.md) · [Deutsch](../../docs/i18n/README.de.md) · [Español](../../docs/i18n/README.es.md) · **Italiano** · [Français](../../docs/i18n/README.fr.md) · [Português](../../docs/i18n/README.pt-BR.md) · [Українська](../../docs/i18n/README.uk.md) · [日本語](../../docs/i18n/README.ja.md) · [简体中文](../../docs/i18n/README.zh-CN.md) · [한국어](../../docs/i18n/README.ko.md)

# JSON Editor

JSON Editor è un editor locale per macOS per lavorare con risposte API, configurazioni ed esportazioni di dati. Seleziona un valore nell’albero e modificalo sul posto. L’indice in Rust punta al testo originale, conservando le cifre dei campi vicini, l’ordine e le chiavi duplicate.

**Versione di anteprima · 0.1.5**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[Scarica per Apple Silicon · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.5/JSON-Editor-0.1.5-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

Apri il DMG e trascina JSON Editor in Applicazioni. Cerca gli aggiornamenti in About. La versione non è autenticata da Apple e macOS può bloccarla.

[Avvio](#start) · [Esempio](#orbit) · [Strumenti](#tools) · [File grandi](#size) · [Scorciatoie](#keys) · [Sviluppo](#dev) · [FAQ](#faq)

> Il progetto è disponibile come codice sorgente su GitHub. Fai una copia dei file importanti. Restano da eseguire le prove su M4 e macOS 15. L’interfaccia è in inglese e polacco, con tema chiaro, scuro o di sistema.

![Lo stesso campo nel testo e nell’albero](../../docs/assets/editor.svg)

<a id="start"></a>

## Avvio

Su un Mac con Apple Silicon e macOS 15 o successivo installa questi strumenti.

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs/) · stable
- [Node.js](https://nodejs.org/) 22.13+ · npm

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

Apri un file con ⌘O o trascinalo nella finestra. Per Quick Look installa Xcode, arresta il server con Control‑C ed esegui questi comandi da `app/`.

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## Esempio

1. Apri [orbit.json](../../examples/orbit.json) ed espandi `probes`. Il secondo oggetto è Europa.
2. Con ⌘P cerca `$.probes[1].online`. Si apre il ramo e il testo evidenzia `false`.
3. Imposta il valore su `true`. Controlla che `9007199254740993` e `2.370` siano invariati. Copia il percorso come JSONPath, JSON Pointer, jq o JavaScript.

![Tre percorsi del campo online](../../docs/assets/paths.svg)

4. Annulla con ⌘Z, apri [orbit-next.json](../../examples/orbit-next.json) e scegli le due schede con ⌘D. **Data** mostra una differenza. **Lines** rileva anche gli spazi. La freccia applica una singola modifica.

![Confronto con una sola modifica](../../docs/assets/compare.svg)

<a id="tools"></a>

## Strumenti

**Modifica.** Sposta o duplica campi, cambia il tipo, ordina gli array per campo ed elimina i valori nulli. Controlla l’anteprima di riparazioni e sostituzioni. Formatta o compatta una selezione.

**Esplorazione.** Filtra l’albero, aggiungi segnalibri e cerca `$.probes[*].name`. È supportata parte della sintassi JSONPath. Usa jq in locale oppure filtra una tabella ed esportala in CSV nell’ordine visualizzato.

**Verifica.** Scegli uno schema JSON locale, uno dei quattro inclusi oppure scaricane uno da SchemaStore. I riferimenti locali possono aprire file JSON nella cartella dello schema e nelle sottocartelle. Genera tipi TypeScript e modelli Swift Codable a partire da un esempio.

**Formati.** JSON, JSONC, JSON5 e JSON Lines hanno regole distinte. Modifica YAML, TOML e XML nel testo con albero di sola lettura. Esamina JSON annidato in stringhe, date Unix e Base64.

**Cronologia.** Confronta schede, file su disco, Git HEAD o fino a 100 versioni locali. Salva la versione ripristinata con ⌘S. Il confronto dei dati mostra fino a 200 differenze per pagina.

L’editor salva le bozze durante la digitazione. Se una bozza è danneggiata, prova a recuperare la scheda dalla copia locale precedente della sessione. Controlla l’avviso e il testo recuperato prima di salvare.

<a id="size"></a>

## File grandi

Fino a 20 MiB si aprono testo e albero. Oltre tale soglia o oltre 10 MiB con una riga di oltre 1 MiB si apre prima l’albero modificabile. Oltre 1 000 000 000 di byte sono disponibili solo pagine di lettura da 64 KiB. La misura riguarda solo analisi e indicizzazione.

[jsonbench](../../scripts/bench-macos.sh) · Apple M5 · macOS 27.0.1 · 99 MiB · 5 333 331 nodes · 159.39 ms (Rust parser + index, n = 1)

Per gli alberi con milioni di righe, scegli la profondità accanto al filtro. L’editor memorizza una posizione ogni 512 righe e ricostruisce le righe visibili durante lo scorrimento.

<a id="local"></a>

## Privacy

Nessun account o telemetria. Bozze e cronologia possono contenere copie complete. Importazione da URL e download degli schemi usano la rete su richiesta. Il controllo manuale confronta la versione e il numero di build con quelli del ramo `main` su GitHub senza scaricare un programma di installazione.

<a id="keys"></a>

## Scorciatoie

| Tasti | Azione |
| --- | --- |
| <kbd>⌘K</kbd> | Comandi |
| <kbd>⌘P</kbd> | Cerca percorso |
| <kbd>⌘D</kbd> | Confronta |
| <kbd>⌘F / ⇧⌘H</kbd> | Trova / sostituisci |
| <kbd>⇧⌘F</kbd> | Formatta |
| <kbd>⇧⌘I</kbd> | Esamina valore |
| <kbd>⇧⌘O</kbd> | Organizza |
| <kbd>⇧⌘B</kbd> | Segnalibro |
| <kbd>⌘[ / ⌘]</kbd> | Indietro / avanti |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | Testo / albero |

<a id="dev"></a>

## Sviluppo

Dopo `npm ci` in `app/` esegui i test dalla radice con Xcode, Python 3 e OpenSSL.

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

**Come uso Quick Look?** Copia `target/release/bundle/macos/JSON Editor.app` in `/Applications` e avvia l’app una volta. Seleziona nel Finder un JSON fino a 10 MiB e premi la barra spaziatrice. Per modificarlo trascinalo sull’icona nel Dock.

## Progetto e licenza

[Come contribuire](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
