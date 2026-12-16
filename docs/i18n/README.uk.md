![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · [Polski](../../docs/i18n/README.pl.md) · [Deutsch](../../docs/i18n/README.de.md) · [Español](../../docs/i18n/README.es.md) · [Italiano](../../docs/i18n/README.it.md) · [Français](../../docs/i18n/README.fr.md) · [Português](../../docs/i18n/README.pt-BR.md) · **Українська** · [日本語](../../docs/i18n/README.ja.md) · [简体中文](../../docs/i18n/README.zh-CN.md) · [한국어](../../docs/i18n/README.ko.md)

# JSON Editor

JSON Editor — локальний редактор для macOS, який допомагає працювати з відповідями API, конфігураціями й експортованими даними. Змініть значення в дереві й перевірте результат у тексті. Індекс на Rust зберігає позиції в оригіналі, тому сусідні числа, порядок і повторювані ключі залишаються без змін.

**Попередня версія · 0.1.4**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[Завантажити для Apple Silicon · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.4/JSON-Editor-0.1.4-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

Відкрийте DMG і перетягніть JSON Editor у Програми. Перевіряйте оновлення в About. Збірка не пройшла нотаризацію Apple, тому macOS може заблокувати запуск.

[Запуск](#start) · [Приклад](#orbit) · [Інструменти](#tools) · [Великі файли](#size) · [Сполучення клавіш](#keys) · [Розробка](#dev) · [FAQ](#faq)

> На GitHub доступний вихідний код. Зробіть копію важливих файлів. Тести на M4 і macOS 15 ще попереду. Інтерфейс доступний англійською та польською зі світлою, темною або системною темою.

![Одне поле в тексті та дереві](../../docs/assets/editor.svg)

<a id="start"></a>

## Запуск

На Mac з Apple Silicon і macOS 15 або новішою встановіть такі інструменти.

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs/) · stable
- [Node.js](https://nodejs.org/) 22.13+ · npm

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

Відкрийте файл через ⌘O або перетягніть у вікно. Для Quick Look встановіть Xcode, зупиніть сервер через Control‑C і виконайте команди з каталогу `app/`.

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## Приклад

1. Відкрийте [orbit.json](../../examples/orbit.json) й розгорніть `probes`. Другий об’єкт — Europa.
2. Натисніть ⌘P і знайдіть `$.probes[1].online`. Дерево розгорнеться, а в тексті буде виділено `false`.
3. Змініть значення на `true`. Перевірте числа `9007199254740993` і `2.370`. Скопіюйте шлях як JSONPath, JSON Pointer, jq або JavaScript.

![Три шляхи до поля online](../../docs/assets/paths.svg)

4. Скасуйте зміну через ⌘Z, відкрийте [orbit-next.json](../../examples/orbit-next.json) і виберіть обидві вкладки через ⌘D. **Data** покаже одну зміну. **Lines** врахує й пробіли. Стрілка переносить окрему зміну.

![Порівняння з однією зміною](../../docs/assets/compare.svg)

<a id="tools"></a>

## Інструменти

**Редагування.** Переміщуйте й дублюйте поля, змінюйте типи, сортуйте масиви за полем. Переглядайте виправлення й заміни перед застосуванням. Форматуйте або стискайте виділений текст.

**Пошук.** Фільтруйте дерево, додавайте закладки та спробуйте `$.probes[*].name`. Підтримується частина синтаксису JSONPath. Використовуйте локальний jq або експортуйте відфільтровану таблицю як CSV у поточному порядку.

**Перевірка.** Виберіть локальну схему JSON, одну з чотирьох вбудованих або завантажте схему зі SchemaStore. Локальні посилання можуть відкривати файли JSON у теці схеми та її підтеках. Створюйте типи TypeScript і моделі Swift Codable за прикладом.

**Формати.** JSON, JSONC, JSON5 і JSON Lines мають окремі правила. Редагуйте текст YAML, TOML та XML з деревом лише для читання. Переглядайте вкладений JSON, час Unix і Base64.

**Історія.** Порівнюйте вкладки, файл на диску, Git HEAD і до 100 локальних версій. Запишіть відновлену версію через ⌘S. Порівняння даних показує до 200 відмінностей на сторінці.

Редактор зберігає чернетки під час введення тексту. Якщо чернетку пошкоджено, він намагається відновити вкладку з попередньої локальної копії сеансу. Перед збереженням перегляньте повідомлення та відновлений текст.

<a id="size"></a>

## Великі файли

До 20 МіБ текст і дерево відкриваються разом. Для більших файлів або файлів понад 10 МіБ з рядком понад 1 МіБ спочатку відкривається дерево з редагуванням. Понад 1 000 000 000 байтів доступні лише сторінки для читання по 64 КіБ. Вимір охоплює лише розбір та індексацію.

[jsonbench](../../scripts/bench-macos.sh) · Apple M5 · macOS 27.0.1 · 99 MiB · 5 333 331 nodes · 159.39 ms (Rust parser + index, n = 1)

Якщо дерево містить мільйони рядків, виберіть глибину поруч із фільтром. Редактор запам’ятовує позицію через кожні 512 рядків і відтворює видимі рядки під час прокручування.

<a id="local"></a>

## Конфіденційність

Без облікового запису й телеметрії. Чернетки та історія можуть містити повні копії. Імпорт за URL і завантаження схем використовують мережу за запитом. Ручна перевірка порівнює номери версії та збірки з даними гілки `main` на GitHub без завантаження інсталятора.

<a id="keys"></a>

## Сполучення клавіш

| Клавіші | Дія |
| --- | --- |
| <kbd>⌘K</kbd> | Палітра команд |
| <kbd>⌘P</kbd> | Пошук шляху |
| <kbd>⌘D</kbd> | Порівняння |
| <kbd>⌘F / ⇧⌘H</kbd> | Пошук / заміна |
| <kbd>⇧⌘F</kbd> | Форматування |
| <kbd>⇧⌘I</kbd> | Перегляд значення |
| <kbd>⇧⌘O</kbd> | Упорядкування |
| <kbd>⇧⌘B</kbd> | Закладка |
| <kbd>⌘[ / ⌘]</kbd> | Назад / уперед |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | Текст / дерево |

<a id="dev"></a>

## Розробка

Після `npm ci` в `app/` запустіть тести з кореня проєкту. Потрібні Xcode, Python 3 й OpenSSL.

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

**Як увімкнути Quick Look?** Скопіюйте `target/release/bundle/macos/JSON Editor.app` у `/Applications` і запустіть застосунок. У Finder виберіть JSON до 10 МіБ і натисніть пробіл. Для редагування перетягніть файл на іконку в Dock.

## Проєкт і ліцензія

[Як долучитися](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
