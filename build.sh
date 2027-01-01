#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
CLI="${SOLIDCRAFT_CLI:-solidcraft-cli}"
(cd crate && cargo test --quiet && cargo build --release --target wasm32-unknown-unknown)
wasm-tools component new crate/target/wasm32-unknown-unknown/release/battery_holders.wasm -o battery-holders/battery-holders.wasm
"$CLI" plugin check battery-holders
"$CLI" plugin test battery-holders --require-cases
rm -f battery-holders.zip
(cd battery-holders && zip -rq ../battery-holders.zip plugin.json battery-holders.wasm icons)
echo "done: battery-holders.zip"
