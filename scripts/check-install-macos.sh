#!/bin/bash
# Diagnose installation and launch registrations without changing user preferences.
set -euo pipefail

app="${1:-/Applications/JSON Editor.app}"
extension="$app/Contents/PlugIns/JSONPreview.appex"
identifier=com.stelmachsystems.jsoneditor
fail() { printf '%s\n' "$1" >&2; exit 1; }
value() { /usr/bin/plutil -extract "$2" raw "$1/Contents/Info.plist"; }

[[ -d "$app" ]] || fail "Brak aplikacji w $app"
[[ -d "$extension" ]] || fail "Brak rozszerzenia JSONPreview.appex"
/usr/bin/codesign --verify --strict --deep "$app"
[[ "$(value "$app" CFBundleIdentifier)" = "$identifier" ]] || fail "Nieoczekiwany identyfikator aplikacji"
[[ "$(value "$extension" CFBundleIdentifier)" = "$identifier.preview" ]] || fail "Nieoczekiwany identyfikator podglądu"
for key in CFBundleVersion CFBundleShortVersionString; do
  [[ "$(value "$app" "$key")" = "$(value "$extension" "$key")" ]] || fail "Różne wersje $key"
done
for bundle in "$app" "$extension"; do
  executable="$bundle/Contents/MacOS/$(value "$bundle" CFBundleExecutable)"
  [[ "$(/usr/bin/lipo -archs "$executable")" = arm64 ]] || fail "Oczekiwano arm64 w $bundle"
done
/usr/bin/plutil -extract CFBundleDocumentTypes xml1 -o - "$app/Contents/Info.plist" |
  /usr/bin/grep -F '<string>public.json</string>' >/dev/null || fail "Brak skojarzenia public.json"
[[ "$(value "$extension" NSExtension.NSExtensionPointIdentifier)" = com.apple.quicklook.preview ]] || fail "Nieprawidłowy punkt rozszerzenia"
types=NSExtension.NSExtensionAttributes.QLSupportedContentTypes
/usr/bin/plutil -extract "$types" xml1 -o - "$extension/Contents/Info.plist" |
  /usr/bin/grep -F '<string>public.json</string>' >/dev/null || fail "Brak podglądu public.json"
printf 'Pakiet %s (%s) i rozszerzenie są zgodne.\n' "$(value "$app" CFBundleShortVersionString)" "$(value "$app" CFBundleVersion)"
# Also check unindexed build directories. Spotlight can miss freshly built packages.
root="$(cd "$(dirname "$0")/.." && pwd)"
for candidate in "$root"/target/{debug,release}/bundle/macos/*.app; do
  [[ -d "$candidate" && ! "$candidate" -ef "$app" ]] || continue
  candidate_id=$(value "$candidate" CFBundleIdentifier 2>/dev/null) || continue
  case "$candidate_id" in
    "$identifier"|"$identifier".*)
      printf 'Dodatkowa kopia w katalogu kompilacji może pojawić się w Finderze: %s\n' "$candidate" >&2
      ;;
  esac
done
plugins=$(/usr/bin/pluginkit -m -v -i "$identifier.preview" -p com.apple.quicklook.preview)
[[ "$plugins" = *"$extension"* ]] || fail "Nie znaleziono tej kopii rozszerzenia w PlugInKit. Uruchom zainstalowaną aplikację i ponów test."
printf 'Quick Look zarejestrowano w %s\n' "$extension"
printf 'Test interaktywny Findera i Docka opisano w RELEASE.md.\n'
