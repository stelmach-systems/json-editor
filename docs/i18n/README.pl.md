![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · **Polski** · [Deutsch](../../docs/i18n/README.de.md) · [Español](../../docs/i18n/README.es.md) · [Italiano](../../docs/i18n/README.it.md) · [Français](../../docs/i18n/README.fr.md) · [Português](../../docs/i18n/README.pt-BR.md) · [Українська](../../docs/i18n/README.uk.md) · [日本語](../../docs/i18n/README.ja.md) · [简体中文](../../docs/i18n/README.zh-CN.md) · [한국어](../../docs/i18n/README.ko.md)

# JSON Editor

Znajdź pole w drzewie, zmień wartość i od razu zobacz tę samą poprawkę w tekście. JSON Editor to lokalny edytor na macOS do pracy z odpowiedziami API, konfiguracją i dużymi eksportami danych.

Rdzeń w Rust zapamiętuje pozycje wartości w oryginalnym tekście. Gdy zmieniasz jedno `false` na `true`, sąsiednie pola zachowują wszystkie cyfry identyfikatora i końcowe zero w `2.370`. W drzewie zobaczysz nawet dwa klucze o tej samej nazwie.

**Wersja rozwojowa · 0.1.5**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[Pobierz na Maca z Apple Silicon · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.5/JSON-Editor-0.1.5-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

Otwórz DMG i przeciągnij JSON Editor do Aplikacji. Kolejne aktualizacje sprawdzisz w oknie „O aplikacji”.

[Uruchomienie](#start) · [Pierwsze kroki](#orbit) · [Narzędzia](#tools) · [Duże pliki](#size) · [Skróty](#keys) · [Dla programistów](#dev) · [FAQ](#faq)

> Pakiet ma podpis ad hoc i nie jest notaryzowany przez Apple. macOS może zablokować pierwsze uruchomienie. Zachowaj kopię ważnych plików. Testy na M4 i macOS 15 są jeszcze przed nami. Interfejs działa po polsku i angielsku, z motywem jasnym, ciemnym lub zgodnym z systemem. Grafiki ilustrują pracę w edytorze.

![Ilustracja tego samego pola w kodzie i drzewie pliku orbit.json](../../docs/assets/editor.svg)

<a id="start"></a>

## Uruchomienie

Na Macu z Apple Silicon i macOS 15 lub nowszym zainstaluj narzędzia Xcode (`xcode-select --install`), stabilny [Rust](https://rustup.rs/) i [Node.js](https://nodejs.org/) 22.13+ z npm. Następnie otwórz Terminal i pobierz projekt.

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

**Otwórz plik** przez ⌘O lub przeciągnij go na okno. Zatrzymaj kursor nad ikoną, aby przeczytać podpowiedź. Paletę poleceń otworzysz przez ⌘K.

**Aby używać podglądu w Finderze**, zainstaluj Xcode i zatrzymaj serwer deweloperski przez Control‑C. Będąc w katalogu `app/`, wykonaj poniższe polecenia. Skrypt dołączy rozszerzenie Quick Look.

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## Pierwsze kroki

1. Otwórz [orbit.json](../../examples/orbit.json) przez ⌘O. Rozwiń w drzewie `probes` i zaznacz drugi obiekt, czyli sondę Europa.
2. Naciśnij ⌘P, wklej `$.probes[1].online` i wybierz wynik. Edytor rozwinie gałąź i zaznaczy `false` w tekście.
3. Zmień wartość w drzewie na `true`. Sprawdź, czy `9007199254740993` i `2.370` pozostały bez zmian. Skopiuj ścieżkę jako JSON Pointer, JSONPath, jq lub JavaScript (`data.probes[1].online`).

![Trzy zapisy ścieżki do pola online sondy Europa po edycji](../../docs/assets/paths.svg)

4. Cofnij zmianę przez ⌘Z. Otwórz [orbit-next.json](../../examples/orbit-next.json) w drugiej karcie. Naciśnij ⌘D, wybierz obie karty i tryb **Dane**. Zobaczysz jedną zmienioną wartość. W trybie **Linie** wykryjesz też zmiany odstępów. Strzałką możesz przenieść jedną poprawkę do edytowalnej karty.

![Porównanie przykładów z jedną zmienioną wartością](../../docs/assets/compare.svg)

<a id="tools"></a>

## Narzędzia

### Edycja tekstu i drzewa

- Zwiń fragment dokumentu, ustaw kilka kursorów albo przejdź z listy błędów do problematycznego miejsca. Przed zatwierdzeniem naprawy przejrzyj propozycje. Niejednoznaczne błędy mogą wymagać ręcznej korekty.
- Zmień nazwę, typ lub pozycję pola, zduplikuj je albo zaznacz kilka elementów w jednym obiekcie. Posortuj tablicę po polu lub usuń bezpośrednie wartości `null`.
- Sformatuj lub zminifikuj zaznaczoną wartość w edytorze tekstu. Wyszukuj wyrażeniem regularnym. Podejrzyj zamiany w kluczach, wartościach lub zaznaczeniu.

### Jak zrozumieć odpowiedź API

Filtr drzewa zachowuje gałęzie nadrzędne i oryginalne indeksy tablic. Przypnij ścieżkę do zakładek, skorzystaj z minimapy lub odszukaj największe gałęzie w statystykach. Wpisz `$.probes[*].name` w ⌘P, a potem `.probes[] | select(.online) | .name` w systemowym jq w Narzędziach. Pierwsze zapytanie zwróci obie nazwy, drugie w pierwotnym pliku wybierze tylko Io.

Tablicę obiektów możesz otworzyć jako tabelę, posortować, przefiltrować po kolumnach i wyeksportować do CSV w kolejności z ekranu. Z wiersza wrócisz do źródła. Widok mieści do 256 kolumn i 100 wierszy na stronę.

### Walidacja, podgląd i generowanie

Wybierz lokalny JSON Schema, jeden z czterech dołączonych schematów lub pobierz wybraną pozycję z [katalogu SchemaStore](../../app/src-tauri/schemas/README.md). Przejdź do błędnego pola i sprawdź opis, dopuszczalne wartości oraz wartości domyślne. Walidacja i podpowiedzi obsługują lokalne `$ref`, np. `typy/adres.json#/$defs/Miasto`. Limit to 32 pliki i łącznie 8 MiB w katalogu schematu i podkatalogach. Odwołania nie uruchamiają pobierania.

Odczytaj czas Unix, kolor, Base64 albo zawartość JWT. Podgląd JWT nie weryfikuje podpisu. Rozwiń JSON osadzony w napisie, popraw go i zapisz z powrotem. Wygeneruj schemat, typy TypeScript lub modele Swift Codable i sprawdź typy wywnioskowane z przykładu.

### Wybór formatu

| Format | Możliwości |
| --- | --- |
| JSON | Ścisła walidacja, wykrywanie powtórzonych kluczy, edycja tekstu i drzewa |
| JSONC / JSON5 | W JSONC komentarze i końcowe przecinki. W JSON5 także m.in. pojedyncze cudzysłowy i klucze bez cudzysłowów |
| JSON Lines / NDJSON | Jedna wartość na wiersz. Puste wiersze i BOM powodują błąd |
| YAML / TOML / XML | Edycja oryginalnego tekstu, kontrola składni i drzewo do odczytu. Konwersja do JSON otwiera nową kartę |
| CSV / YAML | Import i eksport. Limit konwersji i generatorów modeli wynosi 10 MiB |

Importuj odpowiedź GET przez adres HTTP(S) lub obsługiwany wariant polecenia curl. Importer analizuje tekst bez uruchamiania powłoki. Własne nagłówki wymagają HTTPS i wyłączają przekierowania.

### Zapis i odzyskiwanie zmian

Zapis atomowy uwzględnia zmiany na dysku, zachowuje BOM i zakończenia wierszy. Porównuj karty, stan z dysku, lokalny Git HEAD lub do 100 różnych zapisanych wersji pliku. Przywrócenie migawki zmienia zawartość karty. Dopiero ⌘S zapisuje ją na dysku. Integracja z Git odczytuje dane bez tworzenia commitów i zmian w indeksie Git.

Edytor zapisuje brudnopisy podczas pisania. Jeśli brudnopis jest uszkodzony, próbuje odzyskać kartę z poprzedniej lokalnej kopii sesji. Przeczytaj komunikat o odzyskiwaniu i przed zapisem sprawdź przywróconą treść.

<a id="size"></a>

## Duże pliki

| Dokument | Sposób otwarcia |
| --- | --- |
| Do 20 MiB | CodeMirror i drzewo obok siebie, z wyjątkiem przypadku poniżej |
| Powyżej 20 MiB lub powyżej 10 MiB z wierszem dłuższym niż 1 MiB | Najpierw drzewo z edycją JSON w Rust. Można włączyć wirtualizowany podgląd tekstu |
| Powyżej 1 000 000 000 bajtów | Podgląd UTF‑8 tylko do odczytu w stronach po 64 KiB, bez pełnego drzewa |

W pojedynczej próbie na Apple M5 z macOS 27.0.1 parser w wersji release przetworzył **5 333 331 węzłów w 159,39 ms** dla pliku 99 MiB z wcięciami. Czas obejmuje parsowanie i indeksowanie węzłów. Odczyt z dysku, wyświetlenie i gotowość do pracy mierzy się osobno. Zobacz [wyniki](../../SPEC.md) i [skrypt pomiarowy](../../scripts/bench-macos.sh).

Przy milionach wierszy wybierz poziom rozwinięcia obok filtra. Edytor zapamiętuje co 512. pozycję i odtwarza widoczne wiersze podczas przewijania.

<a id="local"></a>

## Prywatność i dane lokalne

Bez konta i telemetrii. Pliki lokalne można edytować bez internetu. Z sieci korzystają import z adresu URL, pobranie wybranego schematu, otwieranie linków oraz ręczne sprawdzanie aktualizacji. Aplikacja z DMG sprawdza podpisany przez projekt manifest na GitHubie. Pobieranie i instalacja wymagają osobnych kliknięć. Własne kompilacje bez klucza porównują tylko wersję i numer kompilacji.

Brudnopisy, ostatnie ścieżki i historia mogą zawierać oryginalne dane. Chroń katalog `~/Library/Application Support/com.stelmachsystems.jsoneditor/`. Aplikacja nie szyfruje dodatkowo tych kopii. W zgłoszeniach używaj fikcyjnych danych.

<a id="keys"></a>

## Nawigacja w 0.1.5

F6 przełącza między edytorem i drzewem. Użyj strzałek do nawigacji, Enter do edycji wartości lub rozwijania gałęzi, F2 do zmiany nazwy i Shift+F10 do otwarcia menu. W ⌘P wypróbuj `$.probes[::-1].name` i `$.probes[?(@.online == true && @.name)].name`. Na liście różnic ⌘D wybierz zmianę strzałkami ↑ ↓ i zastosuj ją po lewej lub prawej stronie przez ⌥← lub ⌥→. Sprawdź wynik przed zapisem.

## Skróty

| Skrót | Działanie |
| --- | --- |
| <kbd>⌘K</kbd> | Paleta poleceń |
| <kbd>⌘P</kbd> | Wyszukiwanie ścieżek i zapytania JSONPath |
| <kbd>⌘D</kbd> | Porównanie wersji |
| <kbd>⌘F / ⇧⌘H</kbd> | Znajdź / podgląd zamian |
| <kbd>⇧⌘F</kbd> | Formatuj |
| <kbd>⇧⌘I</kbd> | Podejrzyj wartość |
| <kbd>⇧⌘O</kbd> | Porządkuj obiekt lub tablicę |
| <kbd>⇧⌘B</kbd> | Dodaj lub usuń zakładkę |
| <kbd>⌘[ / ⌘]</kbd> | Poprzednie / następne miejsce |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | Pokaż lub ukryj tekst / drzewo |

<a id="dev"></a>

## Dla programistów

[jsoncore](../../crates/jsoncore) indeksuje zakresy bajtów. [Tauri 2](../../app/src-tauri) odpowiada za dokumenty, edycję, pliki i migawki. [React, TypeScript i CodeMirror 6](../../app/src) tworzą interfejs. [Quick Look](../../app/quicklook) łączy widok w Swift z indeksem Rust.

Po `npm ci` w `app/` wykonaj testy z głównego katalogu repozytorium. Potrzebujesz Xcode, Pythona 3 i systemowego OpenSSL.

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

**Gdzie znajdę aplikację po kompilacji?**

Skopiuj `target/release/bundle/macos/JSON Editor.app` do `/Applications` i uruchom raz. W Finderze zaznacz plik JSON do 10 MiB i naciśnij spację. Rozwijaj gałęzie strzałkami. Aby otworzyć dokument w edytorze, przeciągnij go z Findera na ikonę aplikacji w Docku. Instalację sprawdzisz przez `scripts/check-install-macos.sh`.

**Jak zaktualizować edytor?**

Przy pierwszej instalacji lub przejściu z wersji 0.1.0 otwórz DMG i przeciągnij **JSON Editor** do katalogu **Aplikacje**. Uruchom zainstalowaną kopię. Kompilator nie jest potrzebny.

Przy kolejnych wydaniach wybierz **O aplikacji → Sprawdź aktualizacje → Pobierz**. Zapisz zmiany i kliknij **Zainstaluj i uruchom ponownie**. Edytor sprawdzi podpis manifestu i sumę pakietu. Zachowa poprzednią aplikację w `~/Library/Application Support/com.stelmachsystems.jsoneditor/Rollback/JSON-Editor-previous.zip`. Przy odmowie uruchomienia przywróci poprzednią kopię. Awaria już po starcie wymaga ręcznego przywrócenia. Potrzebujesz prawa zapisu do `/Applications` lub `~/Applications`. Jeśli macOS zablokuje pakiet, poczekaj na wydanie notaryzowane albo zbuduj sprawdzony kod lokalnie. [Instrukcja budowania pakietów](../../RELEASE.md) opisuje też opcjonalne narzędzia wydań.

**Co warto sprawdzić ręcznie?**

Edytor obsługuje podzbiór JSONPath. Jeśli podczas wykonywania zapytania trzeba zachować ponad milion elementów w jednym kroku, edytor wyświetla ostrzeżenie i przerywa operację. Porównanie pokazuje do 200 różnic na stronie. Błędy składni i duplikaty kluczy powodują automatyczne przejście na Linie. Podpowiedzi schematu pomijają liczby całkowite spoza bezpiecznego zakresu JavaScript. Zewnętrzne przekształcenia, w tym jq, mogą zaokrąglać liczby. Przed eksportem sprawdź długie identyfikatory.

## Projekt i licencja

[Jak pomóc](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
