# Budowanie JSON Editor na macOS

Projekt udostępnia [wydania rozwojowe DMG](https://github.com/stelmach-systems/json-editor/releases) oraz kod źródłowy. Do uruchomienia wystarczy [instrukcja w README](docs/i18n/README.pl.md). Do pakietu z Quick Look przygotuj Xcode i zainstaluj zależności przez `(cd app && npm ci)`. Do pracy lokalnej pomiń sekcję o dystrybucji.

## Wersja lokalna

Wersja aplikacji pochodzi z `app/src-tauri/tauri.conf.json`. Numer kompilacji
to `bundle.macOS.bundleVersion`, zapisywany jako `CFBundleVersion`. W oknie
„O aplikacji” nazwa autora i licencja pochodzą z `app/src-tauri/Cargo.toml`.

W kompilacji bez konfiguracji dystrybucyjnej ręczne sprawdzenie porównuje
wersję z publiczną gałęzią `main`. Przy tej samej wersji decyduje numer
kompilacji. Aby oznaczyć nową kompilację źródeł, zwiększ `bundle.macOS.bundleVersion`
w `app/src-tauri/tauri.conf.json`. Użyj dodatniej liczby całkowitej zapisanej
jako tekst, bez zer na początku. Sam wynik porównania nie pozwala pobrać
instalatora. Wydanie dystrybucyjne zawiera adres repozytorium wydań
i publiczny klucz weryfikacyjny. Klient nie korzysta z konta GitHub ani
tokenów. Kompilację z pierwszym kluczem trzeba raz zainstalować ręcznie.
Starsza wersja bez klucza nie ma jak zweryfikować nowego wydania.

### Pakiet z Quick Look

Z głównego katalogu uruchom `scripts/bundle-macos.sh`. Skrypt buduje wersję
lokalną i dodaje JSONPreview.appex w Contents/PlugIns oraz licencję SchemaStore.
Podpis ad hoc służy wyłącznie do lokalnych testów. Dla wydania podpisz
najpierw rozszerzenie z jego uprawnieniami, potem aplikację. Uwzględnij
rozszerzenie w notaryzacji i sprawdź podgląd public.json w Finderze po instalacji.
Zwykły pakiet Tauri nie wykonuje dodatkowego kroku osadzania rozszerzenia.

`scripts/test-quicklook.sh` buduje bibliotekę Rust i sprawdza widok AppKit
na przykładach z duplikatami, dużymi liczbami, Unicode i szeroką tablicą.
Ten test nie zmienia ustawień rozszerzeń w Finderze.

Po zbudowaniu aplikacji wykonaj `python3 scripts/package-macos.py`.
Skrypt lokalnie sprawdzi podpis pakietu, utworzy obraz ze skrótem do
Applications i zweryfikuje sumę kontrolną przez hdiutil. Wynik znajdziesz
w `target/release/bundle/dmg/`. Podpis ad hoc nie nadaje się do dystrybucji.

### Sprawdzenie instalacji w macOS

Po skopiowaniu pakietu do `/Applications` uruchom zainstalowaną kopię.
W katalogu repozytorium wykonaj `scripts/check-install-macos.sh`.
Skrypt sprawdza podpis, architekturę, zgodność wersji, typ `public.json`
i rejestrację właściwej kopii rozszerzenia w PlugInKit. Możesz podać
inną ścieżkę do pakietu jako pierwszy argument. Skrypt ostrzega też o dodatkowych
kopiach tego edytora w katalogach kompilacji debug i release. Sprawdzenie nie zmienia
skojarzeń plików ani ustawień rozszerzeń.

1. Przygotuj w Finderze dwa pliki JSON. W pierwszym zapisz
   `{"z":12345678901234567890123,"a":2.370,"a":{"emoji":"🍏","karta":[1,2,3]}}`.
   Drugi nazwij `Próba Dock.json` i zapisz w nim `{"status":"otwarto"}`.
2. Zaznacz pierwszy plik i naciśnij spację. Sprawdź kolejność, dwa klucze
   `a`, wszystkie cyfry i końcowe zero. Rozwiń obiekt i tablicę. Sprawdź
   indeksy 0, 1, 2 i zamknij podgląd spacją.
3. Wybierz „Otwórz w aplikacji” i JSON Editor dla pierwszego pliku.
   Sprawdź, czy widać właściwy dokument w karcie.
4. Przeciągnij drugi plik na ikonę JSON Editor w Docku. Powinna pojawić się
   osobna karta ze statusem „otwarto”. Wróć do pierwszej karty i powtórz gest.
   Sprawdź, czy aplikacja uaktywniła drugą kartę i liczba kart pozostała taka sama.

## GitHub Releases · wersje rozwojowe

Wersja 0.1.1 jest pierwszym pakietem z kluczem weryfikacji aktualizacji.
Przy pierwszej instalacji lub przejściu z 0.1.0 pobierz najnowszy DMG. Od 0.1.1 można skorzystać z okna „O aplikacji”. To wersja testowa
z podpisem ad hoc, bez certyfikatu Developer ID i notaryzacji Apple.
macOS może odmówić uruchomienia. Nie wyłączaj zabezpieczeń systemu.
Podpis manifestu chroni kolejne aktualizacje. Nie potwierdza tożsamości
wydawcy Apple przy pierwszej instalacji.

### Przygotowanie następnego wydania rozwojowego

1. Zwiększ X.Y.Z w Tauri, Cargo i npm, uaktualnij pliki blokady zależności,
   numer kompilacji, odnośniki w README oraz `releases/preview/notes.txt`.
   Klient przyjmuje wyłącznie wyższe X.Y.Z. Zachowaj istniejący klucz.
2. Po `(cd app && npm ci)` uruchom
   `python3 -B scripts/package-macos.py --preview --notes releases/preview/notes.txt`.
   Skrypt wbudowuje publiczną część klucza w aplikację, podpisuje manifest
   dla końcowego DMG i sprawdza jego zgodność. Nie publikuje plików.
3. Przetestuj oba pliki z `target/release/bundle/preview/` w katalogu tymczasowym.
   Test nie wykonuje pobranego programu i nie podmienia kopii w Aplikacjach.

```sh
export JSON_EDITOR_UPDATE_PUBKEY="$(cat "$HOME/Library/Application Support/JSON Editor Release/update-public.pem")"
export JSON_EDITOR_RELEASE_REPO=stelmach-systems/json-editor
export JSON_EDITOR_PREVIEW=1
JSON_EDITOR_TEST_RELEASE="$PWD/target/release/bundle/preview" cargo test --locked -p json-editor-app updates::tests::preview_install_smoke -- --ignored --exact
```

4. Utwórz GitHub Pre-release `vX.Y.Z` z plikami `JSON-Editor-X.Y.Z-arm64.dmg`
   i `latest-macos.json`. Opisz brak notaryzacji. Opublikuj identyczny manifest
   w `releases/preview/latest-macos.json` na `main`. Adres `releases/latest`
   pomija wydania wstępne, więc klient pobiera podpisany manifest z gałęzi
   i DMG spod przypisanego do wersji tagu w GitHub Releases.
5. Powtórz test bez `JSON_EDITOR_TEST_RELEASE`, aby zweryfikować kanał publiczny.
   Wyłącz zmienne środowiskowe po zakończeniu testów.

```sh
cargo test --locked -p json-editor-app updates::tests::preview_install_smoke -- --ignored --exact
unset JSON_EDITOR_UPDATE_PUBKEY JSON_EDITOR_RELEASE_REPO JSON_EDITOR_PREVIEW
```

## Konfiguracja dystrybucyjna

Poniższa procedura dotyczy przyszłych stabilnych wydań z Developer ID i notaryzacją. Klucze pozostają poza repozytorium.

### Jednorazowe przygotowanie Maca

1. Właściciel konta Apple Developer Program tworzy [Developer ID Application](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/)
   w Xcode lub na portalu Apple. Do podpisu na tym Macu potrzebny jest również
   odpowiadający mu klucz prywatny w pęku kluczy. Można zaimportować istniejącą
   tożsamość z zabezpieczonego pliku .p12. Przy kilku tożsamościach wskaż pełną
   nazwę lub odcisk SHA-1 przez `JSON_EDITOR_DEVELOPER_ID`.
2. W Terminalu uruchom `xcrun notarytool store-credentials json-editor-notary`.
   [Narzędzie Apple](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow/)
   poprosi interaktywnie o dane. Dla logowania kontem Apple użyj Team ID,
   adresu e-mail i hasła aplikacji. Można też użyć klucza App Store Connect.
   Jeśli profil istnieje, jego nazwę przekaż przez `--profile` lub `NOTARY_PROFILE`.
   Hasła, klucze i plik .p12 pozostają poza repozytorium i czatem.
3. Dla nowego kanału uruchom raz `python3 scripts/package-macos.py --init-key`.
   Powstaną lokalne klucze RSA 3072 w
   `~/Library/Application Support/JSON Editor Release/`. Plik
   `update-private.pem` znajduje się w katalogu 0700 i ma uprawnienia 0600.
   Plik nie jest szyfrowany hasłem. Zabezpiecz jego kopię zapasową w szyfrowanym
   magazynie. Skrypt nie nadpisuje istniejących kluczy. W razie użycia wcześniej
   wydanego klucza pomiń inicjalizację, wskaż plik prywatny przez `--key` lub
   `UPDATE_PRIVATE_KEY_PATH` i publiczny PEM przez `JSON_EDITOR_UPDATE_PUBKEY`.
   Wymiana pary bez migracji odetnie starszych klientów od aktualizacji.
4. Domyślne publiczne repozytorium wydań
   to `stelmach-systems/json-editor`. Parametr `JSON_EDITOR_RELEASE_REPO`
   pozwala wybrać inne repozytorium w formacie właściciel/nazwa. Skrypt
   nie tworzy repozytorium. Kanał nie jest obecnie aktywny.

### Kontrola i budowa wydania

```sh
python3 scripts/package-macos.py --check
```

Kontrola sprawdza tożsamość z kluczem prywatnym, zgodność kluczy aktualizacji,
uwierzytelnianie przez `notarytool history` oraz anonimowy odczyt metadanych
GitHub. Nie przesyła aplikacji. Używa Xcode, Pythona 3.9+ i systemowego OpenSSL.

Przed kolejnym wydaniem zwiększ wersję X.Y.Z oraz numer kompilacji w
`app/src-tauri/tauri.conf.json`. Kanał podpisanych pakietów DMG wymaga
wyższego numeru wersji X.Y.Z. Przygotuj opis zmian w UTF-8 o rozmiarze od 1 do 32768 bajtów.
Poniższe polecenie wysyła do Apple obraz DMG do notaryzacji.

```sh
python3 scripts/package-macos.py --distribution --notes dist/notes.txt
```

Skrypt powtarza kontrolę konfiguracji. Przekazuje do kompilacji jedynie
publiczny klucz aktualizacji i nazwę kanału. Podpisuje rozszerzenie Quick Look
oraz aplikację z Hardened Runtime i znacznikiem czasu. Sprawdza zespół
i podpisy. Następnie podpisuje obraz, czeka na status `Accepted`, dołącza
potwierdzenie Apple i weryfikuje je. W razie odrzucenia pobierz raport przez
`xcrun notarytool log ID_ZGŁOSZENIA --keychain-profile json-editor-notary`.
Na końcu skrypt podpisuje manifest i ponownie sprawdza podpis oraz sumę obrazu.

### Publikacja i sprawdzenie kanału

W katalogu `target/release/bundle/distribution/` powstają pliki
`JSON-Editor-X.Y.Z-arm64.dmg` oraz `latest-macos.json`. Oba należy dodać do
jednego stabilnego wydania GitHub oznaczonego `vX.Y.Z` w publicznym repozytorium
wydań. Żaden skrypt nie publikuje plików. Po publikacji wykonaj

```sh
python3 scripts/package-macos.py --check-published
```

Test pobiera [najnowszy manifest](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases)
spod `releases/latest/download/latest-macos.json`, sprawdza jego podpis
i zgodność wersji z projektem. Następnie pobiera obraz z
`releases/download/vX.Y.Z/JSON-Editor-X.Y.Z-arm64.dmg` i sprawdza rozmiar,
SHA-256 oraz dołączone potwierdzenie Apple. Test nie montuje obrazu.
Na końcu w poprzedniej kompilacji z tym samym kluczem sprawdź ręcznie
„O aplikacji” → „Sprawdź aktualizacje” → „Pobierz”.

## Weryfikacja

Manifest zawiera zakodowane w Base64 pola `payload` i `signature`.
Podpis RSA z SHA-256 obejmuje dokładne bajty danych o wydaniu, w tym
identyfikator aplikacji, platformę, minimalny system, wersję, rozmiar i SHA-256
obrazu. Klient sprawdza podpis przed odczytaniem danych. Limit manifestu to
96 KiB, opisu 32 KiB, pakietu 256 MiB. Pobranie wymaga osobnego kliknięcia.
Po sprawdzeniu długości i sumy kontrolnej obraz trafia do katalogu
`Updates` w pamięci podręcznej aplikacji. „Pokaż w Finderze” ponownie
sprawdza pakiet. Dopiero polecenie „Zainstaluj i uruchom ponownie” rozpoczyna
instalację. Zapisz wszystkie zmiany przed instalacją. Edytor zapisuje sesję,
weryfikuje prywatną kopię obrazu, montuje ją tylko do odczytu i sprawdza
aplikację, jej architekturę i rozszerzenie Quick Look. Wymaga prawa zapisu
w `/Applications` lub `~/Applications` oraz nazwy `JSON Editor.app`.

Edytor tworzy kopię aplikacji w `~/Library/Application Support/com.stelmachsystems.jsoneditor/Rollback/JSON-Editor-previous.zip`.
Po atomowej zamianie pakietów zleca macOS uruchomienie nowej wersji.
Jeżeli samo polecenie otwarcia się nie powiedzie, zamiana jest cofana.
W razie awarii po zaakceptowaniu polecenia przez system zamknij edytor,
rozpakuj kopię i przywróć ją do katalogu Aplikacje. ZIP zawiera aplikację,
bez dokumentów i brudnopisów.

Test `cargo test --locked --workspace updates::tests` korzysta z lokalnych
plików i tymczasowego klucza. Obejmuje skrypt podpisujący, zmianę treści
pakietu, błędny podpis, niewłaściwy system, brak nowszej wersji i anulowanie.
Do testu potrzebne są Python 3 i systemowy OpenSSL. Przed dystrybucją
powtórz sprawdzenie i pobranie z rzeczywistego kanału na docelowym Macu.


Testy `python3 -B scripts/test_release_macos.py` używają kluczy tymczasowych
oraz symulowanych odpowiedzi Apple i GitHub. Nie wymagają konta deweloperskiego.
