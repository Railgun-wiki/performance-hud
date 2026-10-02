#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${HUD_SYSROOT:?Set HUD_SYSROOT to an Ubuntu 24.04 ARM64 sysroot with WebKitGTK 4.1 development libraries}"
HUD_SYSROOT="$(realpath "$HUD_SYSROOT")"
test -f "$HUD_SYSROOT/usr/lib/aarch64-linux-gnu/pkgconfig/webkit2gtk-4.1.pc"
command -v clang >/dev/null
command -v ld.lld >/dev/null
rustup target add aarch64-unknown-linux-gnu
npm ci
cargo run --locked -p hud-protocol --bin export
export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_SYSROOT_DIR="$HUD_SYSROOT"
export PKG_CONFIG_LIBDIR="$HUD_SYSROOT/usr/lib/aarch64-linux-gnu/pkgconfig:$HUD_SYSROOT/usr/share/pkgconfig"
export CC_aarch64_unknown_linux_gnu="$PWD/scripts/arm64-linker.sh"
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="$CC_aarch64_unknown_linux_gnu"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
(cd apps/viewer && ../../node_modules/.bin/tauri build --target aarch64-unknown-linux-gnu --bundles deb -- --locked)
mkdir -p artifacts
cp "${CARGO_TARGET_DIR:-$PWD/target}"/aarch64-unknown-linux-gnu/release/bundle/deb/performance-hud_*_arm64.deb artifacts/
