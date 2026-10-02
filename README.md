# Performance HUD

把 Linux 电脑的实时性能显示到 Redmi 4A 的 Ubuntu / Phosh 副屏。

- **采集端**：Rust、Tokio、Axum，读取 `/proc`、`/sys`，NVIDIA 通过 NVML 动态加载，AMD 通过 amdgpu。
- **显示端**：Tauri 2 + React + TypeScript，原生 Wayland / WebKitGTK，界面资源随应用打包，可离线启动。
- **指标**：CPU 与各核心负载、CPU 温度、内存、GPU 负载/显存/温度、网卡吞吐、物理磁盘吞吐、最近 60 秒趋势。

## 本地交付

`artifacts/performance-hud_0.1.1_arm64.deb` 是 Ubuntu 24.04 ARM64 手机包；`artifacts/hud-agent-linux-x86_64` 是电脑采集端。安装包、二进制和截图未加入 Git，校验值见 `artifacts/SHA256SUMS`。已完成的检查与实机待验项目见 [验证记录](docs/VALIDATION.md)。手机已安装并通过 Wi-Fi 直连；NVIDIA / AMD 采集已实机验证。连接信息与实机检查见 [手机安装记录](docs/DEPLOYMENT.md)，GPU 修正见 [GPU 诊断](docs/GPU.md)。

## 快速开始

### 电脑采集端

开发需要 Rust、Node.js 22.12+ 和 npm；仅构建采集端不需要 GTK/WebKit 开发库。

```sh
npm ci
npm run build:agent
mkdir -p ~/.local/bin
install -m755 artifacts/hud-agent-linux-$(uname -m) ~/.local/bin/hud-agent
hud-agent
```

默认地址 `0.0.0.0:47631`，手机填写电脑的局域网 IP，例如 `192.168.1.10:47631`。通过以下命令读取配对令牌：

```sh
hud-agent --print-token
```

服务第一次启动时生成令牌，保存在 `$XDG_CONFIG_HOME/performance-hud/agent-token`（未设置时为 `~/.config/performance-hud/agent-token`），权限 `0600`。令牌通过 WebSocket 首条认证消息发送，URL 中不携带令牌。

```sh
hud-agent --bind 192.168.1.10:47631 --interval-ms 1000
curl http://127.0.0.1:47631/healthz
```

服务面向可信局域网；默认 HTTP/WS 不加密。需要限制监听接口时使用 `--bind`，网络防火墙须允许目标设备访问 TCP 47631。手机始终是连接客户端，无需监听网络端口。

### 手机应用

在手机安装构建好的 Ubuntu 24.04 ARM64 包：

```sh
sudo apt install ./artifacts/*arm64.deb
performance-hud-wayland
```

也可以点击桌面的“性能副屏”图标。首次启动填写电脑地址和 64 位令牌，点击“保存并连接”。顶部连接状态按钮可打开连接设置；右上角分别切换全屏和深浅色模式，设置页面可以选择外观或退出应用。主题随显示偏好保存，旧配置默认使用深色。

```sh
performance-hud-wayland --software-rendering
performance-hud-wayland --windowed
```

应用在运行期间（包括离线和设置页）通过会话 D-Bus 申请屏幕常亮，退出或进程结束后释放；不改系统电源配置。状态栏显示“屏幕常亮”，设置页显示申请结果；会话服务重启后每 5 秒重试。浏览器预览的常亮由浏览器与系统管理。

应用继承 Phosh 会话和板级 Mesa 配置；`GDK_BACKEND=wayland`，无 Xwayland 依赖。不设置屏幕的物理旋转，横竖屏由 Phosh 控制。显存显示驱动报告的 VRAM，集成显卡的 VRAM 总量不代表全部共享系统内存。

## 构建与开发

```sh
npm ci
npm run protocol
npm run dev:web
npm run dev:viewer
```

`npm run dev:viewer` 自行启动 Vite，不要与前一条同时运行。Web 前端开发地址为 `http://127.0.0.1:1420`。采集服务的根路径也提供已经编译的浏览器预览；浏览器把令牌仅保存在当前 tab 的 sessionStorage。

本机 Tauri 构建需要 GTK3、WebKitGTK 4.1、libsoup 3、D-Bus 等开发库。Ubuntu 24.04：

```sh
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libdbus-1-dev libxdo-dev
npm run build:viewer
```

ARM64 交叉构建参见 [构建说明](docs/BUILD.md)。使用针对 Ubuntu 24.04 的 sysroot，不能把 CachyOS 本机构建的二进制当作手机安装包。

## 测试

```sh
npm ci
npm run protocol
npm run build:web
cargo test --locked --workspace --exclude performance-hud
cargo test --locked -p performance-hud
npm run test:web
npx playwright install chromium
npm run test:e2e
```

采样间隔支持 250–2000 毫秒，默认 1000 毫秒。

测试覆盖屏幕常亮申请/释放、采集差分、设备消失与重新出现、分区/虚拟盘去重、双 GPU、私密配置、认证、协议版本、服务重启恢复及浏览器 HUD。截图位于 `artifacts/`。采集端包含编译时嵌入的 UI，因此更改前端后须重建采集端。

## 启动与维护

已安装电脑采集服务后，在仓库根目录执行：

```sh
./start-service.sh
```

脚本启动用户服务并检查 `/healthz`；重复执行不会启动多个采集器，关闭终端后服务继续运行，不改变开机自启设置。停止服务使用 `systemctl --user stop hud-agent.service`。

电脑端可选用户级服务：

```sh
mkdir -p ~/.config/systemd/user
cp packaging/hud-agent.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now hud-agent.service
journalctl --user -u hud-agent.service
```

手机登录 Phosh 后自动启动（可选）：

```sh
mkdir -p ~/.config/autostart
cp /usr/share/applications/performance-hud.desktop ~/.config/autostart/
```

Tauri 配置存放在 `$XDG_CONFIG_HOME/io.performance-hud.viewer/config.json`，权限 `0600`，保存地址、令牌、字号、GPU 和网卡选择。配置损坏时打开设置后重新保存；也可以移走配置文件后重新配对。只有本地内置页面获得限定的 IPC 权限；无 shell、通用文件访问或远程页面权限。

5 秒无有效样本时标记数据过期，保留最后数值；8 秒无样本会重新连接。重试采用 1/2/4/8/16/30 秒退避及 ±15% 抖动。认证失败和协议不兼容停止自动重试，修改设置或更新程序后重新连接。主机重启时新会话清空旧趋势。WebKit 进程异常退出时自动重新加载，60 秒内最多自动恢复 3 次，之后提供原生重试对话框。

NVIDIA 挂起时跳过设备查询，休眠期间显示未知负载，避免把未知状态当成零。NVML 缺失或权限不足、部分传感器不可读不会阻断其他指标。

卸载：

```sh
sudo apt remove performance-hud
rm -f ~/.config/autostart/performance-hud.desktop
systemctl --user disable --now hud-agent.service
rm -f ~/.config/systemd/user/hud-agent.service ~/.local/bin/hud-agent
systemctl --user daemon-reload
```

配置不会被卸载步骤自动删除，重新安装仍可复用。

详细数据协议见 [PROTOCOL.md](docs/PROTOCOL.md)，手机部署验收见 [ACCEPTANCE.md](docs/ACCEPTANCE.md)。本仓库独立于 `linux-redmi4a`；安装应用不需要修改手机内核或重刷系统。
