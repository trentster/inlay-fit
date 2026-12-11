#!/usr/bin/env bash
# Build into dist/inlay-fit/ (plugin.wasm + plugin.json). Needs rust + wasm32-unknown-unknown + wasm-tools.
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --lib --target wasm32-unknown-unknown
out=dist/inlay-fit
rm -rf "$out"; mkdir -p "$out"
wasm-tools component new target/wasm32-unknown-unknown/release/inlay_fit.wasm -o "$out/plugin.wasm"
# (the manifest ships compact: SolidCraft caps it at 64 KiB; the repo keeps it readable)
python3 -c 'import json,sys; json.dump(json.load(open("plugin.json")), open(sys.argv[1], "w"), separators=(",", ":"), ensure_ascii=False)' "$out/plugin.json"
cp -r icons "$out/"
echo "built $out"
