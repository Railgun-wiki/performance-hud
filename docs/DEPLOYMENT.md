# Redmi 4A 安装记录

2026-10-02，Ubuntu 24.04 ARM64 / Phosh。通过已授权的 USB ADB 与 SSH 安装 `performance-hud 0.1.0`，安装包 SHA256：`df8101d10c394b7e32293afd7ef36c17872ca88b0ef5acc3065f3b14d0195c23`。

## 已完成

- APT 安装成功，仅新增 performance-hud；没有升级或删除其他包，dpkg audit 通过。安装程序保留在手机 `~/Downloads/performance-hud_0.1.0_arm64.deb`。
- `/usr/bin/performance-hud-wayland` 与“性能副屏”桌面入口已安装。应用在现有 Phosh 会话中启动，继承 `FD_MESA_DEBUG=noblit,inorder`，使用默认硬件渲染，主进程及 WebKit 子进程运行。
- 电脑采集端安装到 `~/.local/bin/hud-agent`，用户服务 `hud-agent.service` 已启动；未设为开机自启。
- 已自动配对，电脑令牌与手机配置权限均为 0600。配置内容不写入日志或 Git。
- 通过 ADB reverse 的 USB 通道连接成功：手机端 performance-hud 与转发端口保持 WebSocket 连接，服务健康检查正常。
- GNOME SessionManager 的 Performance HUD inhibitor 已建立，flags=8（禁止空闲）；应用重启后旧 inhibitor 释放并重新申请。应用启动以来未出现新的 GPU hangcheck / fault 日志。

## 当前连接与后续操作

电脑 UFW 阻挡了外部 TCP 47631；本机 sudo 需要用户输入密码。因此手机暂时使用 `127.0.0.1:47631`，通过已授权的 USB 连接转发至电脑采集端。USB 断开后须重新建立转发：

```sh
adb reverse tcp:47631 tcp:47631
```

手机的局域网配置备份在 `~/.config/io.performance-hud.viewer/config.json.lan`，同样为 0600。要使用当前 Wi-Fi 网络，电脑执行：

```sh
sudo ufw allow from 192.168.101.0/24 to any port 47631 proto tcp
```

然后把手机设置中的电脑地址改为 `192.168.101.16:47631` 并保存连接。IP 地址变化时相应调整；令牌无需更换。

电脑重启后可启动采集端：`systemctl --user start hud-agent.service`。手机从“性能副屏”图标打开；此次通过 transient 用户服务 `performance-hud-display.service` 启动，没有添加手机自动启动项。

## 验证边界

安装时手机仍处于锁屏状态。会话常亮请求、应用进程和数据链路已验证；实际 HUD 画面、触摸、屏幕键盘、超过正常熄屏时间的物理屏幕状态与 30 分钟持续渲染验收需要解锁手机后执行。初始 CPU / PSS / RSS 快照及安装日志保存在 `artifacts/phone-install-20261002/`，不能把锁屏状态下的短时采样当作完整运行验收。
