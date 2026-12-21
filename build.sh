#!/bin/sh
# Builds dist/lattice-generator and its zip. Needs the wasm32-unknown-unknown target and wasm-tools.
set -e
cd "$(dirname "$0")"
v=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --lib --target wasm32-unknown-unknown
mkdir -p dist/lattice-generator
wasm-tools component new target/wasm32-unknown-unknown/release/lattice_generator.wasm -o dist/lattice-generator/plugin.wasm
rm -rf dist/lattice-generator/icons
cp plugin.json dist/lattice-generator/
cp -r icons dist/lattice-generator/
(cd dist && rm -f "lattice-generator-$v.zip" && zip -qr "lattice-generator-$v.zip" lattice-generator)
