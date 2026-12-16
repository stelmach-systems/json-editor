#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# The nested Quick Look extension is embedded after bundling. Only submit the
# final signed DMG, even on a developer machine with Tauri credentials exported.
if [[ "${1:-}" == "--distribution" ]]; then
  : "${JSON_EDITOR_DEVELOPER_ID:?Set a Developer ID Application identity}"
  : "${JSON_EDITOR_UPDATE_PUBKEY:?Missing update public key}"
  : "${JSON_EDITOR_RELEASE_REPO:?Missing update repository}"
fi
(
  unset APPLE_SIGNING_IDENTITY APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD
  unset APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID APPLE_API_KEY APPLE_API_KEY_PATH APPLE_API_ISSUER
  cd app
  npm run tauri build -- --bundles app
)
app="target/release/bundle/macos/JSON Editor.app"
ext="$app/Contents/PlugIns/JSONPreview.appex"
mkdir -p "$ext/Contents/MacOS" "$app/Contents/Resources"
cp app/src-tauri/schemas/LICENSE "$app/Contents/Resources/SchemaStore-LICENSE.txt"
cp app/quicklook/Info.plist "$ext/Contents/Info.plist"
for key in CFBundleVersion CFBundleShortVersionString; do
  value=$(plutil -extract "$key" raw "$app/Contents/Info.plist")
  plutil -replace "$key" -string "$value" "$ext/Contents/Info.plist"
done
cargo build --locked --release -p json-preview
xcrun swiftc -O -import-objc-header app/quicklook/Index.h target/release/libpreview.a -target arm64-apple-macosx15.0 -parse-as-library -application-extension \
  -Xlinker -e -Xlinker _NSExtensionMain app/quicklook/Preview.swift -o "$ext/Contents/MacOS/JSONPreview"
sign=(--force --sign -)
if [[ "${1:-}" == "--distribution" ]]; then
  sign=(--force --options runtime --timestamp --sign "$JSON_EDITOR_DEVELOPER_ID")
fi
codesign "${sign[@]}" --entitlements app/quicklook/entitlements.plist "$ext"
codesign "${sign[@]}" "$app"
codesign --verify --strict --deep --verbose=2 "$app"
