#!/bin/sh
# Use jsongen data only. The edit benchmark assumes its record structure.
set -eu
cd "$(dirname "$0")/.."
mkdir -p bench-data
dir=$(mktemp -d bench-data/tree.XXXXXX)
cargo build --locked --release -p jsoncore --bin jsongen
for kind in pretty minified; do
    target/release/jsongen "$kind" 100 "$dir/$kind.json"
    JSON_EDITOR_BENCH_FILE="$PWD/$dir/$kind.json" cargo test --locked -p json-editor-app --lib \
        --config 'profile.test.package.json-editor-app.opt-level=3' \
        --config 'profile.test.package.jsoncore.opt-level=3' \
        tree::bench::native_tree -- --ignored --exact --nocapture
done
