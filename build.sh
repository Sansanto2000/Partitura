#!/usr/bin/env sh
# Compila el núcleo Rust y arma dist/partituras.html.
set -eu
cd "$(dirname "$0")"
rustup target list --installed | grep -q wasm32-unknown-unknown || rustup target add wasm32-unknown-unknown
(cd core && cargo build --release --target wasm32-unknown-unknown)
python3 tools/bundle.py
