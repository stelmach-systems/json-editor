![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · [Polski](../../docs/i18n/README.pl.md) · [Deutsch](../../docs/i18n/README.de.md) · **Español** · [Italiano](../../docs/i18n/README.it.md) · [Français](../../docs/i18n/README.fr.md) · [Português](../../docs/i18n/README.pt-BR.md) · [Українська](../../docs/i18n/README.uk.md) · [日本語](../../docs/i18n/README.ja.md) · [简体中文](../../docs/i18n/README.zh-CN.md) · [한국어](../../docs/i18n/README.ko.md)

# JSON Editor

JSON Editor es un editor local para macOS pensado para respuestas de API, configuraciones y exportaciones de datos. Selecciona un valor en el árbol y edítalo directamente. El índice de Rust apunta al texto original y conserva las cifras de los campos vecinos, el orden y las claves repetidas.

**Versión preliminar · 0.1.4**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[Descargar para Apple Silicon · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.4/JSON-Editor-0.1.4-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

Abre el DMG y arrastra JSON Editor a Aplicaciones. Busca actualizaciones en About. macOS puede bloquear la apertura porque Apple no ha notarizado esta versión.

[Inicio](#start) · [Ejemplo](#orbit) · [Herramientas](#tools) · [Archivos grandes](#size) · [Atajos](#keys) · [Desarrollo](#dev) · [FAQ](#faq)

> El proyecto se distribuye como código fuente en GitHub. Haz una copia de los archivos importantes. Quedan pendientes las pruebas en M4 y macOS 15. La interfaz está disponible en inglés y polaco con tema claro, oscuro o del sistema.

![El mismo campo en el texto y en el árbol](../../docs/assets/editor.svg)

<a id="start"></a>

## Inicio

En un Mac con Apple Silicon y macOS 15 o posterior, instala estas herramientas.

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs/) · stable
- [Node.js](https://nodejs.org/) 22.13+ · npm

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

Abre un archivo con ⌘O o arrástralo a la ventana. Para usar Quick Look, instala Xcode, detén el servidor con Control‑C y ejecuta estos comandos desde `app/`.

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## Ejemplo

1. Abre [orbit.json](../../examples/orbit.json) y despliega `probes`. El segundo objeto es Europa.
2. Pulsa ⌘P y busca `$.probes[1].online`. Se abrirá la rama y verás `false` resaltado en el texto.
3. Cambia el valor a `true`. Comprueba que se conservan `9007199254740993` y `2.370`. Copia la ruta como JSONPath, JSON Pointer, jq o JavaScript.

![Tres rutas al campo online](../../docs/assets/paths.svg)

4. Deshaz el cambio con ⌘Z, abre [orbit-next.json](../../examples/orbit-next.json) y selecciona ambas pestañas con ⌘D. **Data** muestra una diferencia. **Lines** también detecta espacios. La flecha permite aplicar un cambio concreto.

![Comparación con un único cambio](../../docs/assets/compare.svg)

<a id="tools"></a>

## Herramientas

**Edición.** Mueve y duplica campos, cambia su tipo, ordena matrices por un campo o elimina valores nulos. Revisa las reparaciones y sustituciones antes de aplicarlas. Da formato al texto seleccionado o compacta el documento.

**Exploración.** Filtra el árbol, añade marcadores y prueba `$.probes[*].name`. Se admite un subconjunto de JSONPath. Usa jq localmente o filtra una tabla y expórtala a CSV en el orden visible.

**Validación.** Elige un JSON Schema local, uno de los cuatro incluidos o descarga uno de SchemaStore. Las referencias locales pueden abrir archivos JSON de la carpeta del esquema y sus subcarpetas. Genera tipos TypeScript y modelos Swift Codable a partir de un ejemplo.

**Formatos.** JSON, JSONC, JSON5 y JSON Lines tienen reglas propias. Edita YAML, TOML y XML como texto con un árbol de solo lectura. Inspecciona JSON incrustado, fechas Unix o Base64.

**Historial.** Compara pestañas, el archivo en disco, Git HEAD o hasta 100 versiones locales. La versión restaurada se escribe en disco con ⌘S. La vista de datos muestra hasta 200 diferencias por página.

El editor guarda borradores mientras escribes. Si un borrador está dañado, intenta recuperar la pestaña desde la copia local anterior de la sesión. Revisa el aviso y el texto recuperado antes de guardar.

<a id="size"></a>

## Archivos grandes

Hasta 20 MiB se abren el texto y el árbol. Si se supera ese tamaño o si el archivo supera 10 MiB con una línea de más de 1 MiB, se prioriza el árbol editable. Por encima de 1 000 000 000 bytes se muestran páginas de 64 KiB de solo lectura. La medición solo incluye análisis e indexación.

[jsonbench](../../scripts/bench-macos.sh) · Apple M5 · macOS 27.0.1 · 99 MiB · 5 333 331 nodes · 159.39 ms (Rust parser + index, n = 1)

Para árboles con millones de filas, elige la profundidad junto al filtro. El editor guarda una posición cada 512 filas y reconstruye las filas visibles al desplazarte.

<a id="local"></a>

## Privacidad

Sin cuenta ni telemetría. Los borradores y el historial pueden guardar el contenido completo. La importación por URL y la descarga de esquemas usan la red a petición tuya. La comprobación manual compara la versión y el número de compilación con los de la rama `main` de GitHub sin descargar ningún instalador.

<a id="keys"></a>

## Atajos

| Teclas | Acción |
| --- | --- |
| <kbd>⌘K</kbd> | Paleta de comandos |
| <kbd>⌘P</kbd> | Buscar ruta |
| <kbd>⌘D</kbd> | Comparar |
| <kbd>⌘F / ⇧⌘H</kbd> | Buscar / sustituir |
| <kbd>⇧⌘F</kbd> | Formatear |
| <kbd>⇧⌘I</kbd> | Inspeccionar valor |
| <kbd>⇧⌘O</kbd> | Organizar |
| <kbd>⇧⌘B</kbd> | Marcador |
| <kbd>⌘[ / ⌘]</kbd> | Atrás / adelante |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | Texto / árbol |

<a id="dev"></a>

## Desarrollo

Tras ejecutar `npm ci` en `app/`, inicia las pruebas desde la raíz con Xcode, Python 3 y OpenSSL.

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

**¿Cómo uso Quick Look?** Copia `target/release/bundle/macos/JSON Editor.app` a `/Applications` y abre la aplicación una vez. Selecciona un JSON de hasta 10 MiB en Finder y pulsa la barra espaciadora. Arrástralo al icono del Dock para editarlo.

## Proyecto y licencia

[Cómo contribuir](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
