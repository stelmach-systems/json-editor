#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release -p json-preview
xcrun swiftc -parse-as-library -target arm64-apple-macosx15.0 \
  -import-objc-header app/quicklook/Index.h target/release/libpreview.a \
  app/quicklook/Preview.swift app/quicklook/Smoke.swift -o target/release/preview-smoke
target/release/preview-smoke
