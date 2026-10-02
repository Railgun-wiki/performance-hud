# 首版验证记录

日期：2026-10-02。源码与交付产物来自同一次实现；手机安装与实机验收单独执行。

## 已完成

| 检查 | 结果 |
| --- | --- |
| Rust workspace 自动测试 | 20 项通过：采集、协议、认证、原生重连、配置与常亮 |
| React 模型测试 | 5 项通过 |
| Playwright 浏览器测试 | 7 项通过：1280×720、640×360、360×640 两套主题、离线设置/主题持久化、认证失败、过期提示 |
| Rust clippy 全 workspace / all targets | `-D warnings` 通过 |
| TypeScript 与 Vite 生产构建 | 通过 |
| npm 官方 registry 依赖审计 | 0 个已报告漏洞 |
| Python 构建/监测工具与 shell 脚本 | Python 编译检查、bash 语法检查通过；监测脚本 RSS/PSS 采集检查通过 |
| 常亮 D-Bus 测试 | 私有总线验证 Inhibit、cookie、服务所有者与显式 UnInhibit |
| 本机 Wayland 原生启动 | 内置 UI、软件渲染、独立 XDG 配置/缓存启动 8 秒，无崩溃；仅缺失 appmenu-gtk-module 提示 |
| 最终采集二进制真实主机检查 | /healthz、内置 React 资源、认证前不发送指标、连续 2 个样本通过 |
| Ubuntu 24.04 ARM64 交叉构建 | 成功生成 `.deb`，ELF 为 AArch64，最高 GLIBC 符号版本 2.39 |
| `.deb` 内容 | arm64，启动器可执行，只有一个桌面入口，图标与 GTK/WebKit 依赖齐全 |

Rust 测试通过真实本地 WebSocket 验证服务重启后恢复，并验证认证失败与不兼容协议停止重试。GPU 采集测试覆盖双设备、挂起和驱动不可用；首轮 NVIDIA unavailable 记录随后被发现源于采集代码的 NO_ATTACH 初始化标志；驱动本身正常。现已修复并在 RTX 4060 实机验证负载、显存与温度，详见 [GPU 诊断](GPU.md)。

浏览器截图使用协议示例数据及模拟 WebSocket，仅验证界面布局与交互，不能作为手机 GPU 性能结果。常亮另已在手机上验证：会话 inhibitor 有效，超过系统正常 5 分钟空闲时间后仍亮屏，电源设置未修改。

## 构建环境与证据

宿主机 Rust 1.97.0、Node.js 26.10.0、npm 12.2.0。ARM64 sysroot 从 Ubuntu 官方 Noble / updates / security 获取 436 个软件包，逐包核对索引 SHA256。关键运行库：libc6 2.39-0ubuntu8.9、GTK3 3.24.41-4ubuntu1.3、WebKitGTK 2.52.6-0ubuntu0.24.04.1。

`artifacts/` 保存安装包、采集二进制、SHA256SUMS、sysroot 包清单、打包日志、包内容检查、浏览器测试报告和截图，以及本机启动/指标检查结果。产物与构建缓存由 Git 忽略，源码和两套依赖锁文件由 Git 跟踪。

## 手机部署与实机验证

已按用户要求安装并启动手机应用，从临时 USB 通道切换到 Wi-Fi 直连。真实 NVIDIA / AMD 指标、横竖屏画面、网络中断后的过期提示与恢复、超过正常空闲时间的屏幕常亮已验证。安装、连接与验证边界见 [手机安装记录](DEPLOYMENT.md)，30 分钟 CPU/PSS/RSS 记录见 [实机验收结果](PHONE-VALIDATION.md)。

真实触摸和屏幕键盘、设置页长时间空闲、退出后的完整熄屏周期，以及手机 WebKit 连续故障重建仍须人工验收。没有创建远程仓库。
