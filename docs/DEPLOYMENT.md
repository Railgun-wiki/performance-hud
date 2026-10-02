# Redmi 4A 安装记录

2026-10-02，Ubuntu 24.04 ARM64 / Phosh。通过已授权的 USB ADB 与 SSH 安装 `performance-hud 0.1.0`，安装包 SHA256：`df8101d10c394b7e32293afd7ef36c17872ca88b0ef5acc3065f3b14d0195c23`。

## 安装与当前连接

- APT 安装成功，仅新增 performance-hud；没有升级或删除其他包，dpkg audit 通过。安装包保留在手机 `~/Downloads/performance-hud_0.1.0_arm64.deb`。
- `/usr/bin/performance-hud-wayland` 与“性能副屏”桌面入口已安装。应用在现有 Phosh 会话中启动，继承 `FD_MESA_DEBUG=noblit,inorder`，使用默认硬件渲染。
- 电脑采集端安装到 `~/.local/bin/hud-agent`，用户服务 `hud-agent.service` 已启动；未设为开机自启。NVIDIA 修正已部署，RTX 4060 与 AMD 的负载、显存、温度正常，详见 [GPU 诊断](GPU.md)。
- 已配对，电脑令牌与手机配置权限均为 0600。配置内容不写入日志或 Git。
- 用户完成 UFW 放行与手机解锁后，已改为 **Wi-Fi 直连 `192.168.101.16:47631`**。手机地址 `192.168.101.33`，健康检查与 WebSocket 连接通过；临时 ADB reverse 已移除，USB 不再承担指标转发。
- GNOME SessionManager 的 Performance HUD inhibitor 已建立，flags=8（禁止空闲）；应用重启后旧 inhibitor 释放并重新申请。系统 idle-delay 仍为 300 秒，未修改电源策略。

电脑使用的放行规则：

```sh
sudo ufw allow from 192.168.101.0/24 to any port 47631 proto tcp
```

电脑或手机 IP 变化时调整地址与网段；令牌无需更换。USB 配置备份保存在手机 `~/.config/io.performance-hud.viewer/config.json.usb`，权限为 0600。

电脑重启后可启动采集端：`systemctl --user start hud-agent.service`。手机从“性能副屏”图标打开；此次通过 transient 用户服务 `performance-hud-display.service` 启动，没有添加手机自动启动项。

## 0.1.1 界面更新

已升级手机与电脑采集端到 0.1.1。APT 仅升级 performance-hud，保留地址、令牌及显示偏好，dpkg audit 通过。新手机包 SHA256：`cd63ccf2138050e32281da677f1e05d5d3960fdc9b2afe66672c7474a00a732b`，保存在手机 `~/Downloads/performance-hud_0.1.1_arm64.deb`；旧包归档在仓库 `artifacts/archive/`。

连接设置与实时状态合并为插头按钮，太阳/月亮按钮单独切换外观。原生应用已核对深色、浅色、浅色竖屏及从配置加载主题的行为；检查后恢复原有深色、横屏与自动旋转设置。手机与电脑保持 Wi-Fi 配对，配置权限仍为 0600，重启后常亮请求重新建立。截图见 `artifacts/phone-wifi-20261002/hud-0.1.1-*.png`。每次原生截图均使用模式和 UTC 时间戳组成的唯一文件名，并记录 SHA256，避免图片缓存混淆。按钮操作与离线主题保存由浏览器自动测试验证；原生画面通过临时配置切换验证，不能声称已完成人工触摸验收。

## 实机验证

手机解锁后已核对真实 HUD 画面。横屏物理分辨率 1280×720、逻辑 640×360；竖屏物理 720×1280、逻辑 360×640，均使用 2× 缩放。CPU、内存、GPU、网络、磁盘面板完整可见。方向测试仅临时修改 Wayland 输出，之后恢复原有横屏及自动旋转设置；应用不强制方向。

断开手机 Wi-Fi 8 秒，界面保留最后数值并显示数据过期；重新连接网络后自动恢复实时指标。整个过程中主进程与 WebKit 子进程未重启，常亮请求保持有效。超过系统正常 5 分钟空闲时间后，ScreenSaver.GetActive 为 false、背光 bl_power=0 且 actual_brightness=78。

30 分钟资源采样、日志与截图记录见 [实机验收结果](PHONE-VALIDATION.md)。证据位于 `artifacts/phone-wifi-20261002/`；安装阶段 USB 记录位于 `artifacts/phone-install-20261002/`。为读取原生画面与临时切换输出，验收期间额外安装了 `grim`、`wlr-randr` 和 `wtype`，未升级桌面或驱动。

触摸手感、实际屏幕键盘输入、设置页长时间空闲、退出后完整等待熄屏，以及手机上的连续 WebKit 故障重建尚需人工验收；不能用浏览器自动测试或进程存活代替这些项目。
