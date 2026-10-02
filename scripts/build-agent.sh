#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
npm ci
cargo run --locked -p hud-protocol --bin export
npm run build:web
cargo build --locked --release -p hud-agent
mkdir -p artifacts
cp "${CARGO_TARGET_DIR:-$PWD/target}"/release/hud-agent artifacts/hud-agent-linux-$(uname -m)
