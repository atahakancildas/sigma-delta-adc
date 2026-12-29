#!/bin/sh
# Builds the browser version into web/dist.
# Needs: rustup target add wasm32-unknown-unknown
#        cargo install wasm-bindgen-cli --version 0.2.131 --locked   (same version as in Cargo.lock)
set -e
cd "$(dirname "$0")/.."
cargo build --profile web --target wasm32-unknown-unknown --bin sdscope
target=${CARGO_TARGET_DIR:-target}
rm -rf web/dist
wasm-bindgen --target web --no-typescript --out-dir web/dist "$target/wasm32-unknown-unknown/web/sdscope.wasm"
cp web/index.html assets/logo.png web/dist/
ls -l web/dist
