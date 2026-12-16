![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · [Polski](../../docs/i18n/README.pl.md) · [Deutsch](../../docs/i18n/README.de.md) · [Español](../../docs/i18n/README.es.md) · [Italiano](../../docs/i18n/README.it.md) · **Français** · [Português](../../docs/i18n/README.pt-BR.md) · [Українська](../../docs/i18n/README.uk.md) · [日本語](../../docs/i18n/README.ja.md) · [简体中文](../../docs/i18n/README.zh-CN.md) · [한국어](../../docs/i18n/README.ko.md)

# JSON Editor

JSON Editor est un éditeur local pour macOS conçu pour les réponses d’API, les configurations et les exports de données. Modifiez une valeur dans l’arbre et retrouvez-la dans le texte. L’index en Rust conserve les positions dans le document d’origine, ce qui préserve les chiffres voisins, l’ordre et les clés en double.

**Version préliminaire · 0.1.4**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[Télécharger pour Apple Silicon · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.4/JSON-Editor-0.1.4-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

Ouvrez le DMG et glissez JSON Editor dans Applications. Recherchez les mises à jour dans About. Cette version sans notarisation Apple peut être bloquée par macOS.

[Démarrage](#start) · [Exemple](#orbit) · [Outils](#tools) · [Fichiers volumineux](#size) · [Raccourcis](#keys) · [Développement](#dev) · [FAQ](#faq)

> Le code source est disponible sur GitHub. Sauvegardez vos fichiers importants. Les essais sur M4 et macOS 15 restent à faire. L’interface est en anglais et en polonais, avec un thème clair, sombre ou adapté au système.

![Le même champ dans le texte et dans l’arbre](../../docs/assets/editor.svg)

<a id="start"></a>

## Démarrage

Sur un Mac avec puce Apple et macOS 15 ou ultérieur, installez les outils suivants.

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs/) · stable
- [Node.js](https://nodejs.org/) 22.13+ · npm

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

Ouvrez un fichier avec ⌘O ou déposez-le dans la fenêtre. Pour utiliser Coup d’œil, installez Xcode, arrêtez le serveur avec Control‑C et lancez ces commandes depuis `app/`.

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## Exemple

1. Ouvrez [orbit.json](../../examples/orbit.json) et développez `probes`. Le deuxième objet est Europa.
2. Avec ⌘P, recherchez `$.probes[1].online`. L’arbre se déplie et le texte met `false` en évidence.
3. Remplacez la valeur par `true`. Vérifiez que `9007199254740993` et `2.370` sont intacts. Copiez le chemin au format JSONPath, JSON Pointer, jq ou JavaScript.

![Trois chemins vers le champ online](../../docs/assets/paths.svg)

4. Annulez avec ⌘Z, ouvrez [orbit-next.json](../../examples/orbit-next.json) et sélectionnez les deux onglets avec ⌘D. **Data** affiche une différence. **Lines** détecte aussi les espaces. La flèche permet d’appliquer une seule modification.

![Comparaison avec une seule modification](../../docs/assets/compare.svg)

<a id="tools"></a>

## Outils

**Édition.** Déplacez ou dupliquez des champs, changez leur type et triez les tableaux par champ. Examinez les réparations et les remplacements avant de les appliquer. Formatez ou compactez une sélection.

**Exploration.** Filtrez l’arbre, ajoutez des signets et essayez `$.probes[*].name`. Une partie de JSONPath est prise en charge. Utilisez jq en local ou filtrez un tableau et exportez-le en CSV dans l’ordre affiché.

**Validation.** Choisissez un schéma JSON local, l’un des quatre schémas fournis ou un téléchargement depuis SchemaStore. Les références locales peuvent ouvrir des fichiers JSON du dossier du schéma et de ses sous-dossiers. Générez des types TypeScript et des modèles Swift Codable à partir d’un exemple.

**Formats.** JSON, JSONC, JSON5 et JSON Lines ont leurs propres règles. Modifiez le texte YAML, TOML ou XML avec un arbre en lecture seule. Inspectez du JSON dans une chaîne, des dates Unix ou du Base64.

**Historique.** Comparez les onglets, le fichier sur disque, Git HEAD ou jusqu’à 100 versions locales. Enregistrez la version restaurée avec ⌘S. La comparaison de données affiche jusqu’à 200 différences par page.

L’éditeur enregistre les brouillons pendant la saisie. Si un brouillon est endommagé, il tente de restaurer l’onglet à partir de la copie locale précédente de la session. Vérifiez le message et le texte récupéré avant d’enregistrer.

<a id="size"></a>

## Fichiers volumineux

Jusqu’à 20 Mio, le texte et l’arbre s’ouvrent ensemble. Au-delà, ou au-dessus de 10 Mio avec une ligne de plus de 1 Mio, l’arbre modifiable est privilégié. Au-delà de 1 000 000 000 octets, seules des pages de 64 Kio en lecture seule sont disponibles. La mesure couvre uniquement l’analyse et l’indexation.

[jsonbench](../../scripts/bench-macos.sh) · Apple M5 · macOS 27.0.1 · 99 MiB · 5 333 331 nodes · 159.39 ms (Rust parser + index, n = 1)

Pour les arbres de plusieurs millions de lignes, choisissez la profondeur à côté du filtre. L’éditeur mémorise une position toutes les 512 lignes et reconstitue les lignes visibles pendant le défilement.

<a id="local"></a>

## Confidentialité

Sans compte ni télémétrie. Les brouillons et l’historique peuvent contenir des copies intégrales. L’import par URL et le téléchargement de schémas utilisent le réseau sur demande. La vérification manuelle compare les numéros de version et de compilation à ceux de la branche `main` sur GitHub sans télécharger de programme d’installation.

<a id="keys"></a>

## Raccourcis

| Touches | Action |
| --- | --- |
| <kbd>⌘K</kbd> | Commandes |
| <kbd>⌘P</kbd> | Chercher un chemin |
| <kbd>⌘D</kbd> | Comparer |
| <kbd>⌘F / ⇧⌘H</kbd> | Rechercher / remplacer |
| <kbd>⇧⌘F</kbd> | Formater |
| <kbd>⇧⌘I</kbd> | Inspecter |
| <kbd>⇧⌘O</kbd> | Organiser |
| <kbd>⇧⌘B</kbd> | Signet |
| <kbd>⌘[ / ⌘]</kbd> | Précédent / suivant |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | Texte / arbre |

<a id="dev"></a>

## Développement

Après `npm ci` dans `app/`, lancez les tests à la racine du projet avec Xcode, Python 3 et OpenSSL.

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

**Comment utiliser Coup d’œil ?** Copiez `target/release/bundle/macos/JSON Editor.app` dans `/Applications` et lancez l’application une fois. Dans le Finder, sélectionnez un fichier JSON de 10 Mio maximum et appuyez sur Espace. Glissez-le sur l’icône du Dock pour le modifier.

## Projet et licence

[Contribuer](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
