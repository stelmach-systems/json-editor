#!/bin/sh
# Run from any directory on the test Mac. Keep the fixtures for the UI checks.
set -eu
cd "$(dirname "$0")/.."
mkdir -p bench-data
run=$(mktemp -d bench-data/macos.XXXXXX)
cargo build --locked --release -p jsoncore --bins
target/release/jsongen pretty 10 "$run/ten.json"
target/release/jsongen pretty 100 "$run/pretty.json"
target/release/jsongen minified 100 "$run/min.json"
target/release/jsongen deep 100000 "$run/deep.json"
{
    sw_vers
    sysctl -n machdep.cpu.brand_string
    rustc --version
    git rev-parse --short HEAD
    target/release/jsonbench "$run/ten.json" "$run/pretty.json" "$run/min.json" "$run/deep.json"
} > "$run/results.txt"
cat "$run/results.txt"
printf '\n%s\n' "$run/results.txt"
