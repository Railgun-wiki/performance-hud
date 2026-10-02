#!/usr/bin/env bash
set -euo pipefail
: "${HUD_SYSROOT:?Ubuntu 24.04 ARM64 sysroot is required}"
# The ARM64 libgcc development package supplies crtbegin/crtend and libgcc.
exec clang --target=aarch64-linux-gnu --sysroot="$HUD_SYSROOT" --gcc-install-dir="$HUD_SYSROOT/usr/lib/gcc/aarch64-linux-gnu/13" -fuse-ld=lld "$@"
