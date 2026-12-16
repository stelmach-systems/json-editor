# JSON Editor na macOS — stan zgodności

Zakres wersji rozwojowej 0.1.5 dla macOS. Ograniczenia i próby opisano według stanu na 16 grudnia 2026 r.

„Działa” oznacza funkcję zaimplementowaną w aplikacji. „Częściowo” oznacza odczuwalne ograniczenie zakresu. „Do sprawdzenia” oznacza brak pełnego testu docelowego. Szczegóły testów są na końcu. Nie wszystkie kombinacje funkcji były testowane ręcznie.

## Założenia i UX

| Obszar | Stan | Zakres |
| --- | --- | --- |
| Platforma | Działa | Pakiet arm64 dla macOS 15+, Tauri, Rust, React, TypeScript i CodeMirror 6. |
| Wygląd | Działa | Własne komponenty, ikony Lucide, wspólne kolory, motyw jasny, ciemny lub systemowy, ograniczenie animacji i font edytora. |
| Język i obsługa | Działa | PL i EN, F6 między tekstem i drzewem, strzałki, F2, Shift+F10, etykiety dostępności i dymki po najechaniu i z klawiatury, menu systemowe, paleta ⌘K, pasek ścieżki z pozycją kursora. Niskopoziomowe błędy narzędzi mogą być po angielsku. |
| Układ | Działa | Tekst i drzewo, powyżej 20 MiB domyślnie drzewo. ⇧⌘1 i ⇧⌘2 przełączają panele. Pasek stanu pokazuje diagnostykę, tryb, UTF-8, wcięcia, rozmiar, linie i elementy. |
| Lokalność | Działa | Bez kont, telemetrii i automatycznego pobierania schematów. Ruch sieciowy na żądanie przy imporcie, pobraniu schematu, otwieraniu linku lub aktualizacji. Historia, brudnopisy i lista ostatnich plików są lokalne. |
| Informacje i aktualizacje | Częściowo | Autor, wersja, numer kompilacji i licencja są dostępne lokalnie. Ręczne porównanie wersji i numeru kompilacji z gałęzią `main` na GitHubie. Od 0.1.1 pakiet obsługuje podpisane manifesty GitHub Releases, instalację i kopię zapasową. Brak notaryzacji Apple. Sprawdzono aktualizację 0.1.1 → 0.1.2 w aplikacji oraz wycofanie instalacji w katalogu testowym. [Budowanie aplikacji](RELEASE.md). |

## Etap 1 — edycja i odporność na błędy

| Funkcja | Stan | Zakres i ograniczenia |
| --- | --- | --- |
| Edycja tekstu | Działa | Kolorowanie, numery linii, składanie, nawiasy, cudzysłowy, wcięcia z pliku i wiele kursorów. Progi rozmiaru opisano poniżej. |
| Znajdź i zamień | Działa | ⌘F z regex i licznikiem do 500+, ⇧⌘H z podglądem do 100 zmian, zakresem kluczy, wartości lub zaznaczenia, zamianą pojedynczą i zbiorczą. Operacje strukturalne wymagają poprawnego dokumentu. |
| Walidacja | Działa | Po przerwie w pisaniu, wiele błędów, pozycje, lista i przejście do problemu. Kontrola sekwencji specjalnych, UTF-8 i duplikatów kluczy. Do 200 wpisów na rodzaj w UI. |
| Napraw | Działa | Podgląd przed zatwierdzeniem także w trybie natywnym. Naprawia m.in. przecinki, cudzysłowy, klucze, komentarze, literały Pythona i część urwanych dokumentów. W dużym JSON jeden krok obejmuje cały zestaw zmian, po 100 na stronę. Można go cofnąć i ponowić. Niejednoznaczne błędy pozostają do ręcznej edycji. |
| Formatuj i minifikuj | Działa | Całość lub zaznaczona wartość w CodeMirror. Automatycznie, 2 lub 4 spacje albo tabulator. W drzewie przetwarzanie całości w Rust i cofanie. Limit wyniku w CodeMirror 32 MiB, dla operacji natywnej limit wejścia i wyniku 256 MiB. |
| Drzewo i tekst | Działa | Synchronizacja w obu kierunkach, etykiety id i name, liczności, typy, zwijanie i otwieranie do poziomu, rozwinięcie przodków trafienia. |
| Edycja drzewa | Działa | Dodawanie, zmiana nazwy, wartości i typu, usuwanie, duplikowanie, przeciąganie, kolejność i wielokrotny wybór w obrębie kontenera. Cofanie i ponawianie. |
| Ścieżki | Działa | Klikalne segmenty, menu kontekstowe, kopiowanie i skok z ⌘P dla JSONPath, JSON Pointer, prostych ścieżek jq i JavaScript. Wklejony JavaScript nie jest wykonywany. |
| Filtr drzewa | Działa | Klucze, wartości, przodkowie i pierwotne indeksy tablic. Dopasowanie nazwy rodzica zachowuje również trafienia w jego dzieciach. |
| Bezstratność źródła | Działa | Operacje na fragmentach oryginalnego tekstu. Zachowanie cyfr, zapisu dziesiętnego, kolejności, powtórzonych kluczy i Unicode. Ograniczenia zewnętrznych konwersji opisano oddzielnie. |
| Sesja | Działa | Karty, brudnopisy, aktywny dokument, kursor, filtr, stan drzewa, język dokumentu, schemat i zakładki. Puste brudnopisy i podglądy wersji są pomijane. Od 0.1.2 edytor sprawdza sumy brudnopisów, przechowuje poprzednią kopię sesji i zgłasza pominięte karty. Po awarii mogą zniknąć zmiany od ostatniego zapisu sesji. |
| Zapis | Działa | Zapis atomowy, sprawdzanie zmian na dysku, zachowanie BOM i zakończeń linii, zapis kopii, historia oraz do 15 ostatnich ścieżek. |
| Składnia | Działa | JSON, JSONC, JSON5, JSON Lines, ręczny wybór i wykrywanie po rozszerzeniu. Dla nierozpoznanych rozszerzeń analiza treści do 20 MiB. Rozszerzenie .json zachowuje rygorystyczną walidację. Szczegóły JSON5 w [instrukcji](docs/GUIDE.pl.md). |
| Duże pliki | Działa | Postęp i przewijany podgląd po 64 KiB podczas dłuższego indeksowania. CodeMirror do 20 MiB. Powyżej 10 MiB z linią dłuższą niż 1 MiB lub powyżej 20 MiB działa edycja JSON w drzewie i podgląd całego tekstu z wirtualnym podziałem długich linii. Czas pierwszej interakcji na M4 wymaga pomiaru. |
| Integracja z macOS | Działa | Otwieranie, upuszczanie na okno, obsługa zdarzeń Findera, wpisy „Otwórz za pomocą” i [komenda lokalna](scripts/json-editor). Potwierdzono otwieranie kolejnych plików z Findera i powrót do istniejącej karty. Potwierdzono otwieranie pliku przez przeciągnięcie na ikonę w Docku na macOS 27.0.1. Testy na macOS 15 pozostają otwarte. |

## Etap 2 — narzędzia zaawansowane

| Funkcja | Stan | Zakres i ograniczenia |
| --- | --- | --- |
| JSON Schema | Działa | Lokalny plik, cztery wbudowane schematy oraz 1664 pozycje w przeszukiwalnym katalogu [SchemaStore](https://github.com/SchemaStore/schemastore). Wybrany schemat można pobrać i zachować do pracy offline. Błędy ze skokiem, generowanie schematu, propozycje pól, enum, wartości domyślne i opisy po najechaniu. Podpowiedzi do miliona znaków. Względne `$ref` do lokalnych plików JSON w katalogu schematu lub niżej, do 32 plików i 8 MiB łącznie. Bez pobierania zależności z sieci. |
| Zapytania | Działa | Podgląd JSONPath w ⌘P, w tym wybór wielu pól i indeksów, filtry z negacją, koniunkcją i alternatywą, wycinki z krokiem i wyszukiwanie rekurencyjne. Systemowy jq z podglądem w Narzędziach. Wyniki w osobnej karcie. Gdy krok wymaga przechowania więcej niż miliona elementów, zapytanie kończy się ostrzeżeniem bez eksportu częściowego wyniku. JSONPath jest podzbiorem składni. jq może zaokrąglać liczby. |
| Różnice | Działa | ⌘D, tryby Dane i Linie, widok obok siebie, liczniki i skok do miejsca zmiany. Strony po 200 różnic. Przy ponad 200 tys. linii łącznie w środkowej części po pominięciu identycznego początku i końca tryb Linie porównuje pozycyjnie. Przy błędach składni lub duplikatach dostępny jest wyłącznie tryb Linie. Koniec ostatniej linii można scalić po wyrównaniu liczby wierszy. Głębokie i duże struktury mogą być grupowane lub porównywane pozycyjnie. |
| Tabela | Działa | Tablice obiektów, sortowanie, filtry kolumn, przejście do źródła, eksport CSV w kolejności widoku. Do 256 kolumn i 100 wierszy na stronę. |
| JSON w napisie | Działa | ⇧⌘I, odczyt, rozwinięcie, edycja, walidacja i zapis z powrotem do napisu. Można także otworzyć osobną kartę. |
| Inteligentne wartości | Działa | Czas Unix, strefa lokalna i UTC, kolory, URL, Base64 i JWT. Limit 1 MiB. Podgląd JWT nie weryfikuje podpisu. |
| Porządkowanie | Działa | ⇧⌘O, sortowanie kluczy i tablic po polu, usuwanie identycznych zapisów oraz bezpośrednich wartości null. Operacja dotyczy wskazanego kontenera. |
| Statystyki | Działa | Typy, klucze, głębokość, liczności i rozmiary, najczęstsze pola i największe gałęzie. |
| Finder Quick Look | Działa | Rozszerzenie AppKit dla public.json do 10 MiB. Parser jsoncore zachowuje kolejność kluczy, duplikaty oraz zapis liczb. Grupy po 500 pozycji w szerokich węzłach. Spacja w Finderze po instalacji wyświetla rozwijane drzewo, w tym zagnieżdżone tablice i obiekty na macOS 27.0.1. |

## Wersje i nawigacja

| Funkcja | Stan | Zakres i ograniczenia |
| --- | --- | --- |
| Historia lokalna | Działa | Do 100 różnych wersji, czas, wielkość, podgląd i przywracanie z potwierdzeniem przed zapisem. Liczniki względem poprzedniej wersji obliczane w tle. Dla par poprawnych dokumentów JSON bez duplikatów do 64 MiB łącznie liczba zmian danych. Dla pozostałych liczba pozycji linii o różnej treści, uwzględniająca zakończenia wierszy. |
| Wybór wersji | Działa | Dwa niezależne wybory w ⌘D. Można zestawić dwie migawki, karty, bieżącą zawartość dysku lub Git HEAD. |
| Git | Działa | Po włączeniu śledzenia lokalnego HEAD znaczniki pojawiają się w CodeMirror, widoku natywnym i minimapie. Odświeżanie przy edycji, aktywacji okna i co 5 sekund w widocznej karcie. Migawki pozostają stałe. Aplikacja nie zapisuje zmian w repozytorium. |
| Scalanie | Działa | Strzałka przenosi pojedynczą zmianę do wybranej edytowalnej karty. Migawki pozostają chronione. Scalanie w Rust sprawdza obie rewizje. Limit przenoszonej linii lub wartości to 64 MiB. Dokument wynikowy do 20 MiB w CodeMirror lub do 1 GB w edycji natywnej. W trybie dużych plików operacja nie może zepsuć poprawnego JSON. |
| Szybkie przejście | Działa | ⌘P z przybliżonym wyszukiwaniem pełnej ścieżki, zakresem zaznaczenia lub gałęzi oraz skokiem do wyniku. |
| Historia nawigacji | Działa | ⌘[ i ⌘] cofają i ponawiają przejścia w karcie. |
| Zakładki | Działa | ⇧⌘B przypina ścieżkę do karty. Po zmianie indeksów tablicy ścieżka może prowadzić do innego elementu. |
| Minimapa i konspekt | Działa | Kolorowa miniatura całego dokumentu z widocznym obszarem, nawigacją kliknięciem, przeciąganiem i klawiaturą oraz znacznikami problemów, wyników ⌘F i zmian Git. Drzewo pełni funkcję konspektu. |

## Etap 3 — dalsze formaty i import

| Funkcja | Stan | Zakres i ograniczenia |
| --- | --- | --- |
| Import URL lub curl | Działa | Jawne GET po HTTP(S). Adres lub curl z -X GET, --url i nagłówkami -H po HTTPS. Opcja -L dopuszcza do czterech przekierowań na HTTPS wyłącznie bez niestandardowych nagłówków. Bez powłoki i danych logowania w URL. |
| Konwersje i modele | Działa | YAML w obie strony, import i eksport CSV, generowanie TypeScript i Swift Codable. Model jest wnioskowany z przykładu. Swift wymaga jednego typu poza null na pole. Generatory i konwersje mają limit 10 MiB. |
| Ponad 1 GB | Działa | Powyżej 1 000 000 000 bajtów stronicowany podgląd UTF-8 tylko do odczytu po 64 KiB. Bez budowy pełnego indeksu i drzewa. |
| YAML, TOML i XML | Działa | Karty źródłowe z edycją w CodeMirror, sprawdzaniem składni, filtrowanym podglądem struktury, zapisem w oryginalnym formacie, sesją, historią i porównywaniem linii. Drzewo jest podglądem. Konwersja do edytowalnego JSON otwiera nową kartę. Po przekroczeniu progów CodeMirror dostępny jest podgląd tekstowy. |

## Weryfikacja

W 0.1.5 dodano testy regresyjne porównywania niepoprawnego JSON i powtórzonych kluczy, końców linii, indeksów JSON Pointer, limitów JSONPath, dużych wykładników, importu CSV, podpowiedzi schematu i polskich etykiet ⌘F. [Test klawiatury](app/tests/compare.html) odtwarza utratę fokusu po scaleniu w 0.1.4 i sprawdza nawigację w 0.1.5 na tym samym zestawie danych.

Przed wydaniem 0.1.4 na Apple M5 z macOS 27.0.1 wykonano 139 testów Rust, 15 testów Node i 7 testów narzędzi wydania, Clippy z ostrzeżeniami jako błędami, kompilację TypeScript i Vite oraz sprawdzenie przykładowego modelu przez swiftc. Test pliku rzadkiego 1 GiB sprawdza ostatnią stronę, a osobny test sprawdza znak emoji na granicy stron. W osobnej aplikacji QA sprawdzono scalanie elementu w środku tablicy, duże ID, zamianę i ⌘Z, zapytanie jq, generowanie schematu i import CSV.

Sprawdzono także edycję i zapis YAML z komentarzem, przeniesienie 19-cyfrowego ID do nowej karty JSON, wybór trybu Linie, otwieranie TOML i XML oraz wyszukiwanie tsconfig w katalogu. W jednoliniowym pliku o wielkości 11 MB naprawa dwóch błędów dała poprawny JSON. ⌘Z przywróciło oba błędy oraz stan bez niezapisanych zmian. Po restarcie powróciły wszystkie trzy karty źródłowe. Na śledzonym pliku package.json znacznik Git pojawił się przy zmienionej linii i zniknął po cofnięciu.

Próby interfejsu objęły także plik 99 MiB z 5 333 331 węzłami i jednoliniowy dokument 95,5 MiB z 6 956 515 węzłami. Oba otworzyły się w drzewie. Przy drugim potwierdzono obecność suwaka stron w czasie indeksowania. [Test kontrolera Quick Look](scripts/test-quicklook.sh) obejmuje również duplikaty, zapis dziesiętny, kolejność, Unicode, szeroką tablicę i błędny plik.

W wydaniu 0.1.2 testy obejmują przerwanie osobnego procesu po synchronizacji pliku tymczasowego, błąd przed podmianą, uszkodzenie obu kopii sesji, odzyskanie pojedynczej karty, zachowanie dużego brudnopisu i ponowienie zapisu po błędzie.

Po instalacji wersji 0.1.0 (1) w `/Applications` sprawdzono rejestrację rozszerzenia w PlugInKit. W Finderze po naciśnięciu spacji podgląd zachował dwa pola o tej samej nazwie, liczbę 12345678901234567890123 oraz 2.370. Rozwinięcie obu poziomów pokazało emoji i elementy o indeksach od 0 do 2. Polecenie „Otwórz w aplikacji” otworzyło dwa dokumenty w osobnych kartach, w tym ścieżkę ze spacjami i polskim znakiem. Powtórzenie polecenia dla pierwszego pliku uaktywniło jego kartę bez duplikatu.

Po przeciągnięciu testowego pliku JSON na ikonę w Docku edytor pokazał dokument o rozmiarze 101 B w widoku tekstu i drzewa. Walidacja zakończyła się powodzeniem. W obu panelach pozostała liczba 1234567890123456789. Po usunięciu kopii testowych w menu „Otwórz w aplikacji” pozostał jeden JSON Editor. Ponowny test Quick Look na nowym pliku potwierdził rozwijanie tablicy z wartościami `true` i `false`.

| Próba | Odczyt | Parser i indeks węzłów | Indeks linii |
| --- | ---: | ---: | ---: |
| 9,9 MiB | 1,96 ms | 15,81 ms | 2,68 ms |
| 99,0 MiB z wcięciami | 15,17 ms | 159,39 ms | 26,36 ms |
| 95,5 MiB w jednej linii | 21,56 ms | 176,83 ms | 1,54 ms |
| 150 001 węzłów w głębokim dokumencie | 0,56 ms | 2,17 ms | 0,01 ms |

Jednorazowy pomiar jsonbench w trybie release obejmuje rdzeń. Wymaga osobnego pomiaru czas do interakcji w WebKit. Pakiet lokalny z Quick Look zajmuje około 11 MiB przy celu poniżej 20 MB. Obraz DMG zajmuje około 4,7 MiB i przeszedł sprawdzanie sumy kontrolnej. Podpis ad hoc pozwala na lokalne testy. Do potwierdzenia na M4 z macOS 15 pozostają start poniżej 0,5 s, pamięć w spoczynku poniżej 100 MB, 10 MB poniżej 0,5 s, pierwszy widok 100 MB poniżej 1 s, gotowe drzewo poniżej 5 s i reakcja na klawisz poniżej 16 ms. [Procedura pomiarów](scripts/bench-macos.sh).

### Duże dokumenty w 0.1.3

Porównanie z wersją 0.1.2 na tym samym Macu M5. W każdej kolumnie podano mediany trzech prób w kolejności 0.1.2 → 0.1.3. Dokumenty pochodzą z `jsongen`. Plik z wcięciami ma 103 786 224 bajty i 5 333 331 węzłów. Minifikowany ma 100 157 654 bajty i 6 956 515 węzłów.

| Operacja w Rust | Z wcięciami | Jedna linia |
| --- | ---: | ---: |
| Indeksowanie z diagnostyką i przygotowaniem danych dokumentu | 335,8 → 245,8 ms | 426,0 → 295,7 ms |
| Przygotowanie drzewa do poziomu 2 | 22,2 → 20,6 ms | 26,6 → 27,3 ms |
| Przygotowanie drzewa do poziomu 12 | 61,7 → 23,6 ms | 99,6 → 28,5 ms |
| Filtr `łÓdź` | 411,4 → 222,3 ms | 549,6 → 280,8 ms |
| Filtr bez wyników | 390,6 → 215,3 ms | 603,8 → 279,0 ms |
| Zmiana pojedynczej wartości i ponowne indeksowanie | 375,3 → 252,8 ms | 406,4 → 300,0 ms |
| Szczyt pamięci rezydentnej procesu testowego | 514,8 → 479,5 MiB | 536,8 → 528,1 MiB |

Przy poziomie 12 bufor pozycji wierszy w obu próbkach zmniejszył się ze 192 do 1,75 MiB. To pojemność struktur pomocniczych. Edytor nadal potrzebuje pamięci na treść, indeks węzłów, historię cofania i nowy stan podczas edycji. Ręczne rozwijanie poszczególnych gałęzi i filtr korzystają z odrębnej listy pozycji.

[Skrypt pomiarowy](scripts/bench-tree.sh) uruchamia po jednej próbie na plik w profilu testowym z optymalizacją poziomu 3 dla `jsoncore` i `json-editor-app`. Do porównania użyto tego samego scenariusza na kodzie 0.1.2 oraz 0.1.3. Szczyt RSS zmierzono przez `/usr/bin/time -l` dla osobnego procesu testowego każdego pliku. Czasy operacji nie obejmują odczytu pliku, IPC, wyświetlania ani reakcji WebKit. Różnice rzędu pojedynczych milisekund mogą wynikać z obciążenia maszyny.

### Próby z dużymi dokumentami przed 0.1.4

Apple M5, 24 GB, macOS 27.0.1. Jedna próba na każdy plik, ten sam test `tree::bench::native_tree` z optymalizacją poziomu 3 jak powyżej, generator `jsongen pretty 485` i `jsongen minified 995`. Pomiary obejmują rdzeń i edycję pojedynczej wartości. Czas otwierania okna, odczyt pliku, IPC i renderowanie są poza pomiarem. RSS to szczyt pamięci procesu testowego.

| Plik | Węzły | Indeks | Filtr łÓdź | Edycja | RSS |
| --- | ---: | ---: | ---: | ---: | ---: |
| 503 369 073 B, z wcięciami | 25 866 659 | 1,58 s | 1,00 s | 1,42 s | 2,40 GB |
| 996 568 258 B, jedna linia | 69 217 379 | 3,49 s | 2,87 s | 3,96 s | 4,13 GB |

Rozmiar indeksu zależy od liczby węzłów. Porównanie dwóch plików wymaga jednoczesnego utrzymania obu dokumentów w pamięci. Wyniki nie obejmują M4 ani macOS 15.
