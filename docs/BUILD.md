# Ubuntu 24.04 ARM64 构建

显示端目标为 `aarch64-unknown-linux-gnu`。使用 Ubuntu Noble ARM64 的 libc、GTK3、WebKitGTK 4.1、libsoup3 和 D-Bus 开发文件。采集端目标为构建电脑的原生 Linux 架构。

## 准备可重定位 sysroot

宿主机需要 Python 3、tar（支持 xz/zstd）、clang、lld、pkg-config、Rust 和 Node.js。准备脚本直接读取 Ubuntu 官方 main/universe 的 Noble、updates、security ARM64 索引，下载依赖并验证索引中的 SHA256。不执行安装脚本，也不修改宿主机的软件包数据库。

```sh
python3 scripts/prepare-ubuntu-sysroot.py --output build/ubuntu-24.04-arm64
export HUD_SYSROOT="$PWD/build/ubuntu-24.04-arm64"
bash scripts/build-viewer-arm64.sh
```

生成包位于 `artifacts/`，Tauri 原始产物位于 `target/aarch64-unknown-linux-gnu/release/bundle/deb/`。安装包依赖由手机的 apt 解决，不捆绑完整 WebKit。`hud-sysroot-manifest.json` 记录所有包的版本、架构、来源和哈希；构建产物和 sysroot 均被 Git 忽略。

也可传入已经准备好的匹配 sysroot；须包含 `/usr/lib/aarch64-linux-gnu/pkgconfig/webkit2gtk-4.1.pc` 和 `/usr/lib/gcc/aarch64-linux-gnu/13` 的 crt/libgcc 文件。

编译脚本使用 clang 的 ARM64 目标、lld、专用 sysroot 和 `PKG_CONFIG_LIBDIR`；不使用本机 GTK 开发文件。Rustup 只需安装 ARM64 标准库，手机不需要 Rust、Node 或编译器。

## 验证安装包

```sh
file target/aarch64-unknown-linux-gnu/release/performance-hud
readelf -h target/aarch64-unknown-linux-gnu/release/performance-hud
python3 scripts/inspect-deb.py artifacts/*arm64.deb
```

在 Debian/Ubuntu 上也可使用 `dpkg-deb -I` / `dpkg-deb -c`。检查 `Architecture: arm64`、运行库依赖、`performance-hud-wayland` 和桌面入口。

若下载失败，可重复执行准备脚本，已下载且哈希正确的包会复用。首次构建需要几 GB 空间；Redmi 4A 只安装最终包，交叉编译在电脑进行。
