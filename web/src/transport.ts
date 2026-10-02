import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { ConnectionStatus, KeepAwakeStatus, Sample, ServerMessage, ViewerConfig } from './protocol';
import { defaults, normalizeAddress, retryDelay } from './model';
export interface Callbacks { sample: (sample: Sample) => void; status: (status: ConnectionStatus) => void; }
export interface Transport {
  load(): Promise<ViewerConfig>; save(config: ViewerConfig): Promise<void>;
  subscribe(callbacks: Callbacks): Promise<() => void>;
  connect(config: ViewerConfig): Promise<void>; disconnect(): Promise<void>;
  fullscreen(enabled: boolean): Promise<void>; exit(): Promise<void>;
  power(): Promise<KeepAwakeStatus>;
}
export class BrowserTransport implements Transport {
  private callbacks?: Callbacks;
  private socket?: WebSocket;
  private retry?: ReturnType<typeof setTimeout>;
  private watchdog?: ReturnType<typeof setInterval>;
  private generation = 0;
  async load() {
    try { return { ...defaults, ...JSON.parse(localStorage.getItem('hud.preferences') ?? '{}'), token: sessionStorage.getItem('hud.token') ?? '' }; }
    catch { return { ...defaults }; }
  }
  async save(config: ViewerConfig) { if (config.address) normalizeAddress(config.address); if (config.token && !/^[a-fA-F0-9]{64}$/.test(config.token)) throw new Error('令牌应为 64 位十六进制字符串'); if (config.font_scale < .8 || config.font_scale > 1.5) throw new Error('字号无效'); if (!['dark', 'light'].includes(config.theme)) throw new Error('外观无效'); const { token, ...preferences } = config; localStorage.setItem('hud.preferences', JSON.stringify(preferences)); sessionStorage.setItem('hud.token', token); }
  async subscribe(callbacks: Callbacks) { this.callbacks = callbacks; return () => { if (this.callbacks === callbacks) { this.callbacks = undefined; void this.disconnect(); } }; }
  private status(state: string, message: string, retry_in_ms: number | null = null) { this.callbacks?.status({ state, message, retry_in_ms }); }
  async connect(config: ViewerConfig) {
    const address = normalizeAddress(config.address);
    if (!/^[a-fA-F0-9]{64}$/.test(config.token)) throw new Error('令牌应为 64 位十六进制字符串');
    await this.disconnect(); const generation = this.generation; let attempt = 0;
    const open = () => {
      if (generation !== this.generation) return;
      this.status('connecting', '正在连接电脑');
      const ws = new WebSocket(address); this.socket = ws;
      let received = false, fatal = false, session: string | undefined, sequence = -1, last = performance.now(), stale = false;
      ws.onopen = () => { if (generation === this.generation) ws.send(JSON.stringify({ type: 'authenticate', version: 1, token: config.token })); };
      ws.onmessage = event => {
        if (generation !== this.generation) return;
        try {
          const message = JSON.parse(event.data) as ServerMessage;
          if (message.type === 'welcome' && message.version === 1) session = message.session_id;
          else if (message.type === 'sample' && message.sample.version === 1 && message.sample.session_id === session) {
            if (message.sample.sequence <= sequence) return;
            sequence = message.sample.sequence; last = performance.now(); stale = false; received = true;
            this.status('live', '实时连接'); this.callbacks?.sample(message.sample);
          } else {
            fatal = true;
            this.status(message.type === 'error' ? message.code : 'incompatible_version', message.type === 'error' && message.code === 'authentication_failed' ? '令牌错误，请修改连接设置' : '协议不兼容或电脑拒绝连接');
            ws.close();
          }
        } catch { fatal = true; this.status('incompatible_version', '电脑返回的数据格式不兼容'); ws.close(); }
      };
      this.watchdog = setInterval(() => {
        if (generation !== this.generation) return;
        const elapsed = performance.now() - last;
        if (elapsed >= 5000 && !stale) { stale = true; this.status('stale', '数据已过期'); }
        if (elapsed >= 8000) ws.close();
      }, 1000);
      ws.onclose = () => {
        clearInterval(this.watchdog);
        if (generation !== this.generation || fatal) return;
        if (received) attempt = 0;
        const delay = retryDelay(attempt++); this.status('reconnecting', '连接中断，正在重试', delay);
        this.retry = setTimeout(open, delay);
      };
      ws.onerror = () => {}; // The close event owns retry scheduling.
    };
    open();
  }
  async disconnect() { this.generation++; clearTimeout(this.retry); clearInterval(this.watchdog); const ws = this.socket; this.socket = undefined; if (ws) { ws.onclose = null; ws.onmessage = null; ws.onopen = null; ws.close(); } this.status('offline', '尚未连接'); }
  async fullscreen(enabled: boolean) { if (enabled) await document.documentElement.requestFullscreen(); else if (document.fullscreenElement) await document.exitFullscreen(); }
  async exit() { await this.disconnect(); }
  async power() { return { active: false, message: '浏览器预览：常亮由浏览器与系统管理' }; }
}
class NativeTransport implements Transport {
  load() { return invoke<ViewerConfig>('get_config'); }
  save(config: ViewerConfig) { return invoke<void>('save_config', { config }); }
  async subscribe(callbacks: Callbacks) {
    const unlistenSample = await listen<Sample>('hud:metrics', e => callbacks.sample(e.payload));
    try { const unlistenStatus = await listen<ConnectionStatus>('hud:status', e => callbacks.status(e.payload)); return () => { unlistenSample(); unlistenStatus(); void this.disconnect(); }; }
    catch (e) { unlistenSample(); throw e; }
  }
  connect(config: ViewerConfig) { return invoke<void>('connect', { config }); }
  disconnect() { return invoke<void>('disconnect'); }
  fullscreen(enabled: boolean) { return invoke<void>('set_fullscreen', { enabled }); }
  exit() { return invoke<void>('exit_app'); }
  power() { return invoke<KeepAwakeStatus>('get_power_status'); }
}
export const native = isTauri();
export const transport: Transport = native ? new NativeTransport() : new BrowserTransport();
