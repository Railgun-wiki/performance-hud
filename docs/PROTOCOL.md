# Telemetry protocol v1

TCP 47631，HTTP `/healthz`（不包含令牌）及 WebSocket `/ws`。JSON Schema 来自 Rust 类型，`npm run protocol` 同时生成 `schemas/*.v1.json` 和 `web/src/protocol.ts`。`schemas/example.json` 提供完整样本。

客户端在连接建立后 5 秒内发送：

```json
{"type":"authenticate","version":1,"token":"64 hex characters"}
```

服务器仅在认证成功后发送 `welcome`，其中包含 `version`、`session_id`、`sample_interval_ms`，随后发送 `{"type":"sample","sample":{...}}`。认证消息大小限制 8 KiB；客户端接收消息上限 256 KiB。

样本包含：

| 字段 | 意义 |
| --- | --- |
| version | 协议版本，当前为 1 |
| session_id | 主机服务每次启动生成的 UUID |
| sequence | 当前启动会话内递增序号 |
| timestamp_ms | UTC Unix 毫秒时间，仅用于标识采集时刻 |
| hostname | 采集主机名称 |
| cpu | 总负载、按核心编号排序的负载、CPU 温度 |
| memory | MemTotal 和 MemTotal − MemAvailable，单位字节 |
| gpus | 按 PCI 地址识别的设备、vendor、state、负载、驱动报告的 VRAM 与温度 |
| networks | 网卡名称、默认路由标记、接收/发送字节每秒 |
| disks | 物理整盘名称、读取/写入字节每秒 |

缺失、权限不足、首次差分或计数器重置时，对应指标为 `null`。CPU 百分比 0–100；CPU 的 idle 包含 iowait，guest 不重复计入 total。磁盘内核 stat 的扇区计数以固定 512 字节换算；不以设备逻辑扇区大小换算。

GPU state 为 `active`、`suspended` 或 `unavailable`；vendor 为 `nvidia`、`amd`、`intel` 或 `unknown`。Intel 首版仅识别设备，负载为 null。默认网络摘要采用最低 metric 的有效 IPv4 默认路由；无默认路由时可手动选网卡。磁盘排除分区、loop、zram、dm、md 等虚拟设备，汇总物理整盘，不对同一层的分区重复求和。部分磁盘读取失败时摘要未知，不显示不完整总量。

错误消息格式为 `{"type":"error","code":"...","message":"..."}`；code 包括 `authentication_failed`、`incompatible_version` 和 `invalid_message`。服务器发送错误后关闭连接。

每 15 秒发送 WebSocket ping，下一次 heartbeat 前未收到 pong 则关闭连接。客户端按本地单调时钟判断新鲜度，不比较两台机器的系统时钟。新会话清空趋势，同会话重复/倒序样本被忽略。服务端 watch channel 只保存最新样本，单次发送超时 2 秒后断开慢客户端。

Tauri 内置页面通过受限命令 `get_power_status`、`get_config`、`save_config`、`connect`、`disconnect`、`set_fullscreen`、`exit_app`、`retry_renderer` 调用 Rust 层。事件 `hud:metrics` 携带 Sample，`hud:status` 携带连接 state、message、retry_in_ms；无令牌事件广播。浏览器预览使用同一协议，经浏览器 WebSocket 传输适配器接入。

`get_power_status` 返回 `{active, message}`，由 React 每 5 秒查询。常亮属于本地会话功能，不进入网络指标协议。优先使用 `org.freedesktop.ScreenSaver.Inhibit`，回退到 GNOME SessionManager 的 idle inhibition；独立 D-Bus 连接在退出时显式释放，异常退出由会话服务随连接断开清理。
