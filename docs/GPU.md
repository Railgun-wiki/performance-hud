# GPU 采集诊断与修复

2026-10-02，参考 Mission Center 的 Magpie / NVTOP GPU 后端，并在本机 NVIDIA 驱动 615.71.09、RTX 4060 Laptop GPU 上复现。

## 原因

HUD 使用 `NVML_INIT_FLAG_NO_GPUS | NVML_INIT_FLAG_NO_ATTACH` 初始化，再用 PCI 地址获取设备句柄。本机实测：初始化返回成功，但 `nvmlDeviceGetHandleByPciBusId_v2` 返回 `NVML_ERROR_NOT_FOUND`；代码把这个错误丢弃，生成 unavailable 和 null 指标。此前沙箱内缺失 `/dev/nvidia*` 的检查也被误读为主机驱动故障；直接主机检查证明驱动与设备节点正常。

| 初始化 flags | 结果 | PCI 设备句柄 |
| --- | --- | --- |
| 0 | Success | Success |
| 1 / NO_GPUS | Success | Success |
| 2 / NO_ATTACH | Success | Not Found |
| 3 / NO_GPUS + NO_ATTACH | Success | Not Found |

这是该环境中的实测结果，不把它推广为所有驱动版本的行为。

## 修复

- 仅在发现非休眠 NVIDIA 设备时延迟初始化 NVML，使用 NO_GPUS，去掉阻止句柄发现的 NO_ATTACH。
- runtime_status 为 suspended / suspending 时跳过指标查询；启动时全部 NVIDIA 设备休眠则不会初始化 NVML。
- 初始化失败后每 30 秒重试并记录具体错误，驱动恢复后无需重启采集服务。
- 自定义 `/proc`、`/sys` 测试根目录的采集器不接触主机 NVML，避免测试误读真实 GPU。

采集端 11 项测试、clippy `-D warnings` 与 release 构建通过。已部署电脑用户服务；协议和手机安装包无需变更。手机通过 Wi-Fi 收到 NVIDIA / AMD 指标，实机截图位于 `artifacts/phone-wifi-20261002/wifi-gpu-fixed.png`。

后续实时核对中，HUD 显存 1,573,912,576 / 8,585,740,288 字节，换算为 1501 / 8188 MiB，与 `nvidia-smi` 一致，温度均为 56°C。相邻采样的负载为 28% / 29%，采样时刻不同会产生小幅差异。原始对照保存在 `artifacts/phone-wifi-20261002/gpu-comparison.json`。

## 参考

- [Mission Center 官网：GPU 采集由 NVTOP 提供](https://missioncenter.io/)
- [Magpie GPU 后端](https://gitlab.com/mission-center-devs/gng/-/blob/6f112457e2263c257e8b3ef23963bf01b0e51bc7/platform-linux/src/gpus/mod.rs)
- [NVTOP NVIDIA 后端](https://github.com/Syllo/nvtop/blob/master/src/extract_gpuinfo_nvidia.c)：动态加载 NVML，以正常初始化取得设备并读取动态指标。

仅参考接口与运行行为；没有复制第三方源代码到本项目。
