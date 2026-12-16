# JSON Editor

Lekki, zaawansowany edytor JSON na macOS (Apple Silicon, macOS 15+).
Aplikacja wykorzystuje Tauri, rdzeń w Rust i edytor CodeMirror 6 w interfejsie React i TypeScript.

[Porównanie ze specyfikacją](../SPEC.md) · [Plan rozwoju](../ROADMAP.md) · [Przygotowanie wydania i aktualizacji](../RELEASE.md)

## Struktura

- `crates/jsoncore`: bezstratny, tolerancyjny indeks JSON. Dokumentem jest sam
  tekst; parser zapisuje tylko pozycje kluczy i wartości, więc edycja jednego
  elementu nie zmienia reszty pliku.

- `app`: aplikacja Tauri. `app/src-tauri` trzyma dokument w Rust i wysyła do
  interfejsu tylko widoczne linie i wiersze drzewa; `app/src` to interfejs.

## Uruchomienie na Macu

Wymagane: narzędzia wiersza poleceń Xcode (`xcode-select --install`),
[Rust](https://rustup.rs) i Node.js 22.13+ z npm.

```sh
cd app
npm ci
npm run tauri dev            # tryb deweloperski
npm run tauri build -- --no-bundle  # kompilacja testowa bez dodatkowej aplikacji w Finderze
cd ..
scripts/test-quicklook.sh    # test kontrolera podglądu AppKit
scripts/bundle-macos.sh      # lokalny pakiet .app z Quick Look
python3 scripts/package-macos.py   # lokalny DMG z gotowego pakietu
scripts/json-editor dane.json
```

Aby otworzyć plik, przeciągnij go na okno edytora lub jego ikonę w Docku.
Możesz też użyć ⌘O albo polecenia `scripts/json-editor dane.json`. Skrypt
wybiera kolejno instalację w `/Applications`, instalację w `~/Applications`
i lokalny pakiet release. `scripts/json-editor --print-app` pokazuje wybraną
ścieżkę bez uruchamiania aplikacji. Skrypt nie modyfikuje PATH.
Do testów TypeScript przez `cd app && npm test` użyj Node 22.13+.

### Podgląd w Finderze

Po zainstalowaniu pakietu z Quick Look uruchom aplikację, zaznacz plik JSON
w Finderze i naciśnij spację. Rozwijaj obiekty i tablice strzałkami przy
wierszach. Podgląd obsługuje dokumenty do 10 MiB. Aby edytować plik, wybierz
w Finderze „Otwórz w aplikacji” i JSON Editor. Aplikacja nie zmienia
domyślnego edytora. [Sprawdzenie instalacji](../RELEASE.md#sprawdzenie-instalacji-w-macos).

## Testy i pomiary

```sh
cargo test --release
cargo build --release
mkdir -p bench-data
target/release/jsongen pretty 100 bench-data/pretty.json
target/release/jsongen minified 100 bench-data/min.json
target/release/jsongen deep 100000 bench-data/deep.json
target/release/jsonbench bench-data/*.json
```

## Praca z dokumentem

- Najedź na ikonę lub przejdź do niej klawiszem Tab, by zobaczyć opis i skrót.
  Esc ukrywa dymek. Opisy są dostępne po polsku i angielsku.
- Kliknij **błędy i ostrzeżenia** na dole okna, aby przejść do konkretnego miejsca.
  Walidacja wykrywa niepoprawne sekwencje specjalne, surowe znaki sterujące
  oraz błędy UTF-8. Powtórzone klucze w tym samym obiekcie, także zapisane
  jako np. "a" i "\u0061", powodują ostrzeżenie. Lista pokazuje do 200 wpisów
  każdego rodzaju. Parser rejestruje do 10 000 błędów składni.
- **Napraw** pokazuje oryginał i propozycję obok siebie. Anuluj lub zatwierdź
  zmiany. Jedno ⌘Z cofa całą naprawę. Niejednoznaczne sekwencje, np. \q,
  wymagają ręcznej korekty.
- **Formatuj** (⇧⌘F) i **Minifikuj** działają na zaznaczonej wartości JSON,
  a przy braku zaznaczenia na całym dokumencie. Na dolnym pasku wybierz
  wykrywanie wcięć, dwie lub cztery spacje albo tabulator. Limit wyniku
  formatowania wynosi 32 MiB i chroni przed nadmiernym rozrostem wcięć.
- Przy **zapisie** edytor sprawdza SHA-256 zawartości pliku na dysku.
  Gdy plik zmienił się lub zniknął, możesz anulować zapis, wybrać inną
  ścieżkę albo świadomie zastąpić lub odtworzyć plik. Ponowna zmiana
  wymaga kolejnej decyzji. Brudnopis zachowuje punkt odniesienia po restarcie.
  Edytor pamięta BOM i końce linii LF, CRLF i CR. Przy mieszanych zakończeniach
  i zmianie liczby wierszy dopasowuje je na podstawie porównania linii.

- **⌘P** w trybie **Auto** interpretuje zapytania zaczynające się od `$` jako
  JSONPath. Wybierz **Tekst**, aby znaleźć dosłowny znak `$` lub spacje,
  albo ogranicz wyniki do **Kluczy** lub **Wartości**. Wyszukiwarka sprawdza
  oryginalny zapis, pomija komentarze i liczy po jednym trafieniu na klucz
  lub wartość. Wielka litera ASCII w zapytaniu włącza rozróżnianie wielkości liter.
  Zaznacz tekst albo kliknij element drzewa przed otwarciem ⌘P, a potem włącz
  **W zaznaczeniu** lub **W gałęzi**. JSONPath zawsze startuje od korzenia.
  Przykłady to `$.items[0,2]`, `$.items[::-1]` oraz `$.items[?(@.price < 10 && !@.hidden)]`.
  Filtr `!@.hidden` oznacza brak pola. Wartość `false` sprawdzisz przez `@.hidden == false`.
  Obsługiwane są też `||`, nawiasy i indeksy w filtrze, np. `@.tags[0]`.
  Wybór trafienia czyści filtr, rozwija
  jego przodków i przewija drzewo do właściwego wiersza. Filtr nad drzewem
  przeszukuje klucze i wartości niezależnie od wielkości liter. Esc czyści filtr.
- **Tabela** pokazuje zaznaczoną tablicę obiektów lub pierwszą taką tablicę
  w dokumencie. Nagłówki sortują, pola pod nimi filtrują. Kliknięcie wiersza
  prowadzi do źródła. Eksport CSV obejmuje wszystkie przefiltrowane wiersze,
  również poza bieżącą stroną, w kolejności z tabeli. Limit to 256 kolumn.
  Tabela odrzuca zduplikowane nazwy pól. Podgląd komórek skraca długie wartości.
- **JSON Schema** sprawdza dokument na żądanie według lokalnego pliku.
  Kliknięcie błędu prowadzi do elementu wskazanego przez JSON Pointer.
  Walidator pokazuje do 200 błędów. Walidacja i podpowiedzi obsługują wewnętrzne
  odwołania i względne `$ref` do lokalnych plików JSON, np. `typy/adres.json#/$defs/Miasto`.
  Plik główny i zależności muszą mieścić się w jego katalogu lub podkatalogach
  (do 32 plików i 8 MiB łącznie). Odwołania nie pobierają plików z sieci.
  Użyj tego samego wydania specyfikacji, ścieżek bez kodowania procentowego i fragmentów
  JSON Pointer. Pakiety wieloplikowe nie obsługują zagnieżdżonych `$id` ani odwołań dynamicznych.
  Walidacja wymaga jednoznacznych kluczy i korzysta z osobnego modelu serde_json,
  więc ma ograniczenie głębokości i precyzji liczb. Nie zmienia tekstu dokumentu.
- **⌘D** porównuje z inną kartą, migawką lub lokalnym Git HEAD. Tryb Dane
  ignoruje formatowanie i kolejność kluczy. Przy powtórzonych kluczach
  lub błędach składni edytor automatycznie przechodzi do trybu Linie.
  Jeśli brakuje końcowego znaku nowego wiersza, najpierw wyrównaj liczbę
  wierszy, a następnie zastosuj zmianę zakończenia. Po scaleniu możesz
  kontynuować nawigację strzałkami. Tryb Linie porównuje tekst po
  ujednoliceniu LF i CRLF oraz pominięciu BOM. Każda strona pokazuje do 200 różnic.
  Po pominięciu identycznego początku i końca dokumentów przy ponad 200 tys. linii
  łącznie porównanie jest pozycyjne. Wstawienie linii może wtedy przesunąć kolejne wyniki. Otwarta karta Git jest migawką tylko do odczytu. Ikona Git obok
  ścieżki włącza znaczniki względem aktualnego HEAD w obu widokach tekstu.
  Aplikacja odświeża je po edycji, aktywacji okna i co 5 sekund w aktywnej karcie.
  Ikona warstw przełącza minimapę ze znacznikami błędów, wyników ⌘F i zmian Git.
  Kliknij lub przeciągnij widoczny obszar, aby przejść do innej części dokumentu.
- **Przywróć wersję** pojawia się po wybraniu wcześniejszego zapisu w ⌘D.
  Przywrócenie wymaga potwierdzenia. Dopiero ⌘S zapisuje zmianę na dysku.
  W CodeMirror można ją cofnąć przez ⌘Z. Przed przywróceniem w trybie dużych
  plików trzeba zapisać istniejące zmiany.

### Skróty i narzędzia

| Skrót | Działanie |
| --- | --- |
| ⌘K | Paleta poleceń, także ostatnie pliki i narzędzia |
| ⇧⌘1 i ⇧⌘2 | Przełącz widoczność tekstu i drzewa |
| ⌘[ i ⌘] | Przejdź do poprzedniego lub kolejnego miejsca |
| ⇧⌘B | Przypnij ścieżkę albo usuń ją z zakładek |
| ⇧⌘H | Podgląd zamiany w kluczach, wartościach lub zaznaczeniu |
| ⇧⌘O | Sortuj klucze, sortuj tablicę po polu, usuń identyczne elementy lub wartości null |

W ⌘P wklej skopiowaną ścieżkę JSONPath, JSON Pointer, jq lub JavaScript.
Tryb **Ścieżki** dopasowuje kolejne znaki, więc możesz pominąć część nazwy.
Prawy przycisk na segmencie paska ścieżki kopiuje ścieżkę do tego miejsca.

F6 przenosi fokus do drzewa i z powrotem do widocznego edytora. Użyj ↑ ↓, Home, End,
Page Up i Page Down do nawigacji, ← → do zwijania i rozwijania, Enter do edycji
wartości lub przełączenia gałęzi, F2 do zmiany nazwy i Shift+F10 do otwarcia menu.

Na liście różnic ⌘D użyj ↑ ↓ do wyboru, Enter do otwarcia, ⌥← lub ⌥→ do scalenia.
Limit przenoszonej wartości lub linii to 64 MiB. Wynik musi mieścić się w limicie
edytora (20 MiB dla CodeMirror i 1 GB dla dużych plików). Edycja natywna blokuje
zmianę, która uszkodziłaby poprawny JSON. Cofnij pojedyncze scalenie przez ⌘Z.

W ⌘D wybierz po obu stronach karty lub wersje. Dostępny jest również bieżący
stan pliku na dysku. Strzałki pomiędzy kolumnami przenoszą jedną zmianę
w wybranym kierunku. Sprawdź wynik przed zapisaniem. Liczba po Δ oznacza
zmiany względem poprzedniego zapisu, gdy obie wersje mieszczą się w limicie.

Menu **Narzędzia** i ⌘K udostępniają m.in. systemowy jq, generatory schematu,
TypeScript i Swift, import CSV i konwersje YAML. Wynik otwieraj jako nową kartę
JSON lub zapisuj jako osobny plik. W oknie importu YAML, TOML, XML i CSV
można też zapisać źródło. Zamknięcie tego okna kończy sesję importu.
W przypadku URL wklej adres HTTP(S) lub np. `curl -X GET "https://example.org/data.json"`.
Opcje `-H` i `--header` wymagają HTTPS bez przekierowań. Opcja `-L` pozwala
na najwyżej cztery przekierowania HTTPS bez własnych nagłówków. Edytor
przyjmuje pojedyncze żądanie GET i nie uruchamia powłoki.
Dopiero przycisk **Pobierz JSON** wysyła żądanie. Nie podawaj sekretów w URL.
Limit narzędzi wynosi 10 MiB. jq ma 3 sekundy na przetwarzanie i może zaokrąglać liczby.

W **JSON Schema** wybierz lokalny schemat lub pozycję z katalogu SchemaStore.
Cztery schematy są wbudowane. Przycisk SchemaStore otwiera dodatkowo lokalny
indeks 1664 pozycji. Dopiero **Pobierz i użyj** pobiera wskazany schemat HTTPS.
Aplikacja zapisuje sprawdzony schemat w katalogu danych, aby działał offline.
Po zamknięciu panelu CodeMirror korzysta z podpowiedzi i opisów. Wybrany
schemat jest przypisany do karty do czasu użycia przycisku **Odłącz**.

### Podgląd wartości

Ustaw kursor na liczbie lub napisie w edytorze albo wybierz wartość w drzewie.
Użyj **⇧⌘I**, ikony oka przy ścieżce, menu kontekstowego lub polecenia
**Podgląd wartości** w ⌘K. Podgląd działa lokalnie i obejmuje pojedyncze
wartości do 1 MiB, także w dużych plikach.

- Zagnieżdżony obiekt lub tablicę JSON możesz otworzyć w nowym brudnopisie.
  Możesz też poprawić zawartość i zapisać ją z powrotem do napisu.
  Oryginalny zapis liczb i powtórzone klucze pozostają zachowane.
- Link HTTP(S) można otworzyć w przeglądarce.
- Dla czasu Unix sprawdź czas lokalny i UTC. Przełącznik pozwala skorygować
  automatyczny wybór sekund lub milisekund.
- Kolory HEX, RGB(A) i HSL(A) mają próbkę. Base64 i Base64URL pokazują tekst
  UTF-8 lub pierwsze 128 bajtów w zapisie szesnastkowym.
- JWT pokazuje nagłówek i dane bez sprawdzania podpisu. Zawartość tokena
  pozostaje w oknie podglądu, dopóki samodzielnie jej nie skopiujesz.

### O aplikacji

Kliknij ikonę **ⓘ**, wybierz **O aplikacji JSON Editor** w menu macOS lub
wyszukaj polecenie w ⌘K. Numer wersji, kompilacja, autor i licencja są
dostępne bez sieci. **Sprawdź aktualizacje** wysyła żądanie wyłącznie po
wywołaniu polecenia. Aplikacja nie wysyła danych otwartych dokumentów.
W kompilacji lokalnej aplikacja odczytuje wersję i numer kompilacji z pliku
`app/src-tauri/tauri.conf.json` na gałęzi `main`. Przy równych wersjach porównuje
numery kompilacji. Na przykład `0.1.0 (10)` jest nowsza niż `0.1.0 (9)`,
a `0.2.0 (1)` jest nowsza niż obie. Przy niezmienionych numerach edytor nie
wykryje różnic w kodzie. Przycisk **Wydania na GitHubie** prowadzi do pakietów DMG.
Przy pierwszej instalacji pobierz najnowszy DMG z [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases).
Po skopiowaniu do Aplikacji kolejne wydania instalujesz w oknie „O aplikacji”.
Kliknij **Pobierz**, zapisz zmiany i wybierz **Zainstaluj i uruchom ponownie**.
Wydania rozwojowe nie są notaryzowane przez Apple i macOS może je zablokować.
[Konfiguracja wydania i weryfikacja kanału](../RELEASE.md#konfiguracja-dystrybucyjna).

### Składnia pliku

Edytor dobiera składnię po rozszerzeniu. Zmień ją w dolnym pasku, aby ponownie
sprawdzić tę kartę bez konwersji pliku. Wybór wraca razem z kartą po restarcie.
Zmiana rozszerzenia przy zapisie nie konwertuje danych.

| Tryb | Zachowanie w edytorze |
| --- | --- |
| JSON | Ścisły dla `.json`. Przy nierozpoznanym rozszerzeniu do 20 MiB edytor sprawdza też treść. Tylko tutaj działa **Napraw**. |
| [JSONC](https://jsonc.org/) | Dla `.jsonc` dopuszczamy komentarze `//` i `/* … */` oraz opcjonalne przecinki na końcu. |
| [JSON5](https://spec.json5.org/) | Dla `.json5` także m.in. pojedyncze cudzysłowy, klucze bez cudzysłowów, `0x10`, `+.5`, `Infinity` i `NaN`. |
| [JSON Lines](https://jsonlines.org/) | Pliki `.jsonl` i `.ndjson` zawierają po jednej wartości JSON w wierszu. Pusty wiersz i BOM powodują błąd. |
| YAML, TOML i XML | Otwórz źródło przez ⌘O lub utwórz nową kartę w ⌘K. Edytuj tekst z kolorowaniem składni. Karta pamięta oryginalny format, brudnopis i historię. |

Drzewo YAML, TOML i XML przedstawia wynik konwersji. Użyj **Otwórz jako JSON**,
aby edytować strukturę w osobnej karcie. ⌘S na karcie źródła zachowuje komentarze
i oryginalny zapis. Historia porównuje wiersze. Podgląd nie obsługuje m.in.
aliasów YAML i deklaracji DTD w XML. Poza limitami CodeMirror dostępny jest
tylko podgląd tekstowy tych trzech formatów.

W JSONC i JSON5 formatowanie i minifikacja zachowują komentarze i oryginalny
zapis liczb oraz napisów. Drzewo blokuje operację, która wycięłaby komentarz.
W takim przypadku zmień tekst ręcznie, jeśli plik mieści się w CodeMirror.
W JSON5 identyfikatory bazują na Unicode XID z obsługą m.in. `$` i `_`.
Rzadkie znaki mogą zachowywać się inaczej niż w ECMAScript. JSON Schema
odrzuca `Infinity`, `NaN` i liczby szesnastkowe przekraczające 128 bitów.

W JSON Lines drzewo, tabela, JSONPath i JSON Schema widzą wirtualną tablicę.
Wyrażenie `$[0]` wybiera pierwszy rekord, a `$[*].id` pola `id` ze wszystkich
rekordów. **Formatuj** i **Minifikuj** zachowują po jednym rekordzie na linię.
Zapis pomija nawiasy i przecinki wirtualnej tablicy. Otwarcie wyników JSONPath
w nowej karcie tworzy zwykłą tablicę JSON.

### Edycja drzewa

- **Plus** po prawej stronie obiektu lub tablicy dodaje pole lub element.
  Tryb JSON przyjmuje całą wartość, np. `[1, 2]` lub `1.200`. W trybie Tekst
  edytor sam dodaje cudzysłowy i zabezpiecza znaki specjalne. ⌘Enter zatwierdza.
- **⌘ i kliknięcie** wybiera kolejne elementy tego samego obiektu lub tablicy.
  **Shift i kliknięcie** zaznacza zakres do 10 000 elementów, również poza
  widoczną częścią drzewa. Przy aktywnym filtrze użyj ⌘, aby nie objąć ukrytych pól.
- **Przeciągnij uchwyt** po lewej stronie wiersza. Górna i dolna krawędź
  wskazują pozycję przed lub za wierszem, środek kontenera dodaje na końcu.
  Pola można przenosić między obiektami, a elementy między tablicami.
  Esc przerywa przeciąganie. Menu kontekstowe pozwala przesunąć zaznaczenie
  w górę lub w dół. Zaznaczone elementy zachowują kolejność z dokumentu.
- **Usuń zaznaczone** usuwa grupę w jednym kroku. Przenoszenie i usuwanie
  grup można cofnąć jednym ⌘Z. Przed zmianami struktury popraw składnię JSON.
- Kliknij element ścieżki nad tekstem, aby wrócić do jego miejsca w drzewie.
  Etykieta obiektu pokazuje wartości pól `id` i `name` z pierwszych 32 pól.
  Ikona wykresu obok filtra wyświetla statystyki całego dokumentu. Głębokość
  oznacza liczbę zagnieżdżonych kontenerów, a rozmiary tablic i obiektów
  liczbę ich bezpośrednich elementów.

### Duże pliki

Pliki UTF-8 do 20 MiB otwierają się w CodeMirror. Gdy plik przekracza
10 MiB i zawiera linię dłuższą niż 1 MiB lub gdy cały plik przekracza 20 MiB, tekst pozostaje
w Rust. Wiersze dłuższe niż 4000 bajtów mają wirtualne kontynuacje oznaczone
przez ↳. Widok pozwala dotrzeć do końca linii bez jej obcinania. W trakcie
dłuższego indeksowania powyżej 20 MiB można przeglądać plik po 64 KiB.
W trybie JSON **Napraw** pokazuje zmiany po 100 na stronę. Jedno zatwierdzenie
stosuje wszystkie wskazane poprawki. W razie potrzeby powtórz naprawę.
Edytuj wartości i klucze
dwuklikiem w drzewie. Menu kontekstowe umożliwia również usuwanie i duplikowanie.
Zmiana ponownie indeksuje dokument w tle. Przyciski Cofnij i Ponów przy filtrze
działają na edycjach drzewa. Każdy stos przechowuje do 100 operacji i ma budżet
64 MiB na zmienione fragmenty. Ostatnia operacja pozostaje dostępna również
po przekroczeniu budżetu. Zamknięcie karty lub zastąpienie całego dokumentu
migawką czyści stosy. Brudnopisy i historia zapisanych wersji działają osobno.
W trybie drzewa Rust formatuje i minifikuje cały dokument, do 256 MiB wejścia
i wyniku. Powyżej 20 MiB aplikacja otwiera samo drzewo. Przycisk lewego
panelu przywraca podgląd tekstu. Powyżej 1 GB dostępny jest wyłącznie
podgląd stronicowany po 64 KiB, bez ładowania całego pliku do pamięci.

W ⌘D licznik Δ pokazuje zmiany danych od poprzedniego zapisu. Dla par
powyżej 64 MiB łącznie, niepoprawnego JSON oraz formatów źródłowych
oddzielny licznik wskazuje pozycje wierszy różniących się treścią.

Historia (do 100 różnych zapisów na plik) i brudnopisy są przechowywane lokalnie
w `~/Library/Application Support/com.stelmachsystems.jsoneditor/`. Duży brudnopis
i każda migawka zajmują na dysku miejsce odpowiadające pełnej zawartości pliku.

### Odzyskiwanie kart po awarii

Od 0.1.2 aplikacja planuje zapis sesji po 0,8 s przerwy albo po 5 s ciągłej edycji.
Wolny dysk lub obciążenie komputera mogą ten zapis opóźnić. Po awarii mogą
zniknąć ostatnie zmiany. Zapis sesji nie modyfikuje plików źródłowych.

Przy starcie edytor odczytuje `session.json` i sprawdza sumy SHA-256 nowych
brudnopisów. Jeśli sesja jest uszkodzona, próbuje odczytać `session.previous.json`.
Przy uszkodzeniu pojedynczej karty zachowuje pozostałe i szuka wcześniejszego
brudnopisu po ścieżce lub identyfikatorze karty bez nazwy. Sprawdź komunikat
nad kartami. Przed nadpisaniem oryginału porównaj odzyskany tekst z dyskiem
lub użyj ⇧⌘S, aby zapisać osobną kopię.

Jeśli brakuje karty, przed dalszą pracą skopiuj katalog danych w bezpieczne miejsce.
Uszkodzone migawki `recovery-*.json` można przejrzeć ręcznie. Pole `text` zawiera
tekst, a pole `draft` wskazuje plik `draft-<identyfikator>.json`. Poprzednia sesja
może zawierać zamknięte karty. Kopie odzyskiwania pozostają na dysku i aplikacja
ich nie szyfruje. Jeśli odczyt sesji jest niemożliwy, edytor wstrzymuje zapisy
brudnopisów. Zapisz dokumenty ręcznie przed ponownym uruchomieniem.

### Praca z dużym drzewem w 0.1.3

Przy wielu milionach elementów wybierz poziom rozwinięcia obok filtra.
Edytor zapamiętuje co 512. pozycję i odtwarza widoczne wiersze podczas przewijania.
Po ręcznym rozwinięciu gałęzi lub włączeniu filtra przechowuje listę widocznych pozycji.
Przy dużych plikach operacja edycji nadal wymaga pamięci na nowy indeks dokumentu.
Jeśli edytor zgłosi zmianę rozmiaru podczas odczytu, zaczekaj na zakończenie eksportu
i otwórz plik ponownie.

## Powtarzalny test macOS

Uruchom `./scripts/bench-macos.sh` w repozytorium. Skrypt tworzy osobny katalog
w `bench-data/`, generuje cztery dokumenty i zapisuje pomiary rdzenia z modelem
procesora i wersją macOS w `results.txt`. Do testu okna użyj zainstalowanej
aplikacji lub uruchom wersję testową przez `cd app && npm run tauri dev`.
Zamknij wcześniej drugą kopię, jeśli korzysta z tej samej sesji.

1. Otwórz `pretty.json` i `min.json`. Oba powinny wystartować z samym drzewem.
2. Przez ⌘P wyszukaj `$.records[-1].address.city`. Sprawdź przewinięcie i ścieżkę.
3. Zmień miasto w drzewie. Po chwili zamknij i uruchom aplikację, sprawdź brudnopis.
4. Zapisz testowy plik i porównaj go z poprzednią wersją. Przywróć ją i zapisz.
5. Otwórz `deep.json` i sprawdź, czy indeks powstał bez błędów.
6. Wklej tekst do nowego brudnopisu i natychmiast zamknij aplikację przez ⌘Q.
   Po ponownym uruchomieniu sprawdź zawartość. Następnie zamknij tę kartę przez
   ⌘W i wybierz „Nie zapisuj”. Po kolejnym restarcie karta powinna pozostać zamknięta.

Pomiar na Apple M5, macOS 27.0.1, kompilacja release, mediana trzech kolejnych
uruchomień `jsonbench` na tych samych plikach po zakończeniu kompilacji.
Czasy obejmują parser i indeks węzłów. Indeks linii zmierzono osobno.
Nie mierzono czasu do pierwszej klatki okna ani opóźnienia klawiatury.

| Dokument | Rozmiar | Parser i węzły | Indeks linii |
| --- | ---: | ---: | ---: |
| Z wcięciami | 9,9 MiB | 12,76 ms | 2,37 ms |
| Z wcięciami | 99,0 MiB | 126,43 ms | 23,14 ms |
| Jedna linia | 95,5 MiB | 152,96 ms | 1,39 ms |
| 100 000 poziomów | 0,7 MiB | 1,91 ms | 0,01 ms |
