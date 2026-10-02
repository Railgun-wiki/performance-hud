# Redmi 4A 实机验收结果

日期：2026-10-02，Ubuntu 24.04 ARM64、Phosh / Phoc、WebKitGTK 2.52.6。使用现有 `FD_MESA_DEBUG=noblit,inorder` 和默认硬件渲染。手机 4 核、MemTotal 1,877,776 KiB；横屏逻辑 640×360 / 物理 1280×720，竖屏逻辑 360×640 / 物理 720×1280。

## 30 分钟记录

记录范围为新主题功能更新之前的手机 0.1.0 与修正后的 NVIDIA 采集端，2026-10-02 22:01:16–22:31:16（UTC+8）。每约 10 秒记录，覆盖 1800 秒、180 组完整样本；期间包含 Wi-Fi 中断与方向切换，CPU 最大值包含这些操作。未把新版的短时检查当作另一轮 30 分钟测试。

| 进程 | PID | 单核 CPU 中位数 / P95 | PSS 中位数 / 最大值 | RSS 最大值 |
| --- | --- | --- | --- | --- |
| performance-hud | 3040 | 2.28% / 2.48% | 97.82 / 98.11 MiB | 177.34 MiB |
| WebKitNetworkProcess | 3060 | 0.10% / 0.20% | 28.81 / 28.82 MiB | 60.36 MiB |
| WebKitWebProcess | 3076 | 13.89% / 15.60% | 208.98 / 231.14 MiB | 309.77 MiB |
| 合计 | — | 16.28% / 18.21% | 335.61 / 357.78 MiB | 547.16 MiB |

CPU 100% 表示一个核心；合计中位数约为四核总能力的 4.1%。RSS 相加包含重复的共享页，评估占用优先使用 PSS。三个 PID 在全部样本中保持不变。主进程和网络进程内存稳定；WebKit 渲染进程 PSS 从第 5–10 分钟中位数 206.70 MiB 增至第 25–30 分钟 226.71 MiB。短时记录不能确定增长原因或排除长期泄漏，后续应观察更长时间的趋势。

- 结束时应用 active，Wi-Fi WebSocket ESTABLISHED，/healthz 正常。
- ScreenSaver.GetActive 为 false；backlight bl_power=0、actual_brightness=78；Performance HUD inhibitor flags=8。系统 idle-delay 始终保持 300 秒。
- 记录时间段内没有新的 GPU hangcheck / fault / DRM error，也没有显示服务日志条目。系统仍提示忽略既有损坏的历史 journal 文件，因此这些结论针对可读取的本次日志与进程采样。
- Wi-Fi 断开 8 秒后显示过期数据，重连后恢复；状态截图已保存。
- 通过临时 Wayland 输出配置核对横竖屏，所有面板完整可见，之后恢复原有 transform=270、scale=2 和自动旋转设置。

证据：`artifacts/phone-wifi-20261002/usage-30min.csv`、`usage-30min-summary.json`、`hud-phone-accept-final.log`、`after-30min.png`、`portrait.png`、`network-stale.png`、`network-recovered.png`。日志不含配对令牌；监测脚本只记录进程名与资源，不记录命令行。

## 0.1.1 界面更新

合并连接设置与状态按钮，使用插头图标；独立太阳/月亮按钮切换深浅色，设置中提供外观选择。偏好通过原生配置保存，旧配置缺少 theme 时默认深色，离线首次启动可保存主题。新增兼容性和离线持久化验证；7 项浏览器测试通过，覆盖 1280×720、640×360、360×640 与两套主题。

手机更新包与界面检查结果见 [安装记录](DEPLOYMENT.md)。0.1.1 的原生画面为短时验证；上表不是浅色模式的长期运行统计。

## 尚需人工验证

实际触摸手感、屏幕键盘输入、设置页长时间空闲、退出后完整等待正常熄屏，以及手机 WebKit 连续崩溃重建。自动布局测试、会话 inhibitor 和短时画面不能替代这些检查。
