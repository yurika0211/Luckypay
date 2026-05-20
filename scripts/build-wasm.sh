#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

mkdir -p public
cargo build --release --target wasm32-unknown-unknown --manifest-path frontend-wasm/Cargo.toml
cp frontend-wasm/target/wasm32-unknown-unknown/release/luckypay_frontend.wasm public/luckypay_frontend.wasm
echo "Built public/luckypay_frontend.wasm"
