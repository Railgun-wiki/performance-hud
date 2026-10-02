#!/usr/bin/env bash
# Start the installed collector as a user service; no sudo or terminal needed afterward.
set -euo pipefail

if ! command -v systemctl >/dev/null || ! command -v curl >/dev/null; then
  printf '启动需要 systemctl 和 curl。\n' >&2
  exit 1
fi

if ! load_state=$(systemctl --user show hud-agent.service --property=LoadState --value); then
  printf '无法访问当前用户的 systemd 会话，请在已登录的桌面会话中运行。\n' >&2
  exit 1
fi
if [[ "$load_state" != loaded ]]; then
  printf '尚未安装 hud-agent.service，请按仓库 README 的“启动与维护”完成安装。\n' >&2
  exit 1
fi

if ! systemctl --user start hud-agent.service; then
  printf '启动失败，请查看：journalctl --user -u hud-agent.service -n 30\n' >&2
  exit 1
fi

for ((attempt = 0; attempt < 20; attempt++)); do
  if systemctl --user is-active --quiet hud-agent.service &&
      curl --noproxy '*' --fail --silent --max-time 1 http://127.0.0.1:47631/healthz >/dev/null; then
    printf 'Performance HUD 采集服务已就绪。\n'
    printf '电脑预览：http://127.0.0.1:47631/\n'
    printf '手机使用已保存的电脑地址和令牌连接。关闭终端后服务继续运行。\n'
    printf '停止服务：systemctl --user stop hud-agent.service\n'
    exit 0
  fi
  sleep 0.5
done

printf '服务未通过健康检查，请查看：journalctl --user -u hud-agent.service -n 30\n' >&2
exit 1
