import { useEffect, useState, type CSSProperties } from 'react';
import type { ConnectionStatus, KeepAwakeStatus, ViewerConfig } from './protocol';
import { appendFrame, bytes, defaults, gpuFor, networkFor, percent, totalRate, type Frame } from './model';
import { native, transport } from './transport';

function Icon({ name }: { name: 'sun' | 'moon' | 'connection' | 'screen' | 'cpu' | 'memory' | 'gpu' | 'network' | 'disk' | 'close' | 'power' }) {
  const paths = { moon: 'M20 15a8 8 0 0 1-11-11A9 9 0 1 0 20 15', connection: 'M7 3v4m10-4v4M5 7h14v4a7 7 0 0 1-14 0V7m7 11v4', sun: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8M12 2v3m0 14v3M2 12h3m14 0h3M5 5l2 2m10 10 2 2M5 19l2-2M17 7l2-2', screen: 'M8 3H3v5m13-5h5v5M3 16v5h5m13-5v5h-5', cpu: 'M6 6h12v12H6zM9 9h6v6H9zM9 2v4m6-4v4M9 18v4m6-4v4M2 9h4m-4 6h4m12-6h4m-4 6h4', memory: 'M3 7h18v10H3zM7 10v4m5-4v4m5-4v4M6 17v3m4-3v3m4-3v3m4-3v3', gpu: 'M3 6h18v12H3zM1 18h4m3-7a3 3 0 1 0 6 0 3 3 0 0 0-6 0M17 9h2m-2 3h2M7 18v3m5-3v3', network: 'M3 8a14 14 0 0 1 18 0M6 12a9 9 0 0 1 12 0M9 16a4 4 0 0 1 6 0M12 20h.01', disk: 'M5 4h14l3 13H2zM2 17v4h20v-4M6 19h.01M10 19h.01', close: 'M6 6l12 12M6 18 18 6', power: 'M12 2v10M6 5a9 9 0 1 0 12 0' };
  return <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={paths[name]} /></svg>;
}
function Sparkline({ history, value, color, fixed = false, now }: { history: Frame[]; value: (frame: Frame) => number | null | undefined; color: string; fixed?: boolean; now: number }) {
  const frames = history.filter(f => now - f.arrived <= 60000);
  const values = frames.map(value); const maximum = fixed ? 100 : Math.max(1, ...values.filter((v): v is number => v != null && Number.isFinite(v))) * 1.15;
  let path = '', connected = false;
  frames.forEach((frame, i) => { const v = values[i]; if (v == null || !Number.isFinite(v)) { connected = false; return; } const x = Math.max(0, Math.min(300, 300 - (now - frame.arrived) / 200)); const y = 68 - Math.min(1, Math.max(0, v / maximum)) * 60; path += `${connected ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)} `; connected = true; });
  return <svg className="sparkline" viewBox="0 0 300 76" preserveAspectRatio="none" role="img" aria-label="最近 60 秒趋势"><path className="gridline" d="M0 8H300M0 38H300M0 68H300"/><path d={path} fill="none" stroke={color} strokeWidth="2" vectorEffect="non-scaling-stroke"/></svg>;
}
function Reading({ value, unit = '%', suffix }: { value: number | null | undefined; unit?: string; suffix?: string }) {
  return <div className="reading"><span>{value == null ? '—' : value.toFixed(1)}</span><span className="unit">{value == null ? '' : unit}</span>{suffix && <small>{suffix}</small>}</div>;
}
function Temp({ value }: { value: number | null | undefined }) { return <span className="temperature">{value == null ? '— °C' : `${Math.round(value)} °C`}</span>; }
const darkColors = { cpu: '#a8ed93', memory: '#79c9ff', gpu: '#c9a4ff', io: '#70ddd1' };
export function App() {
  const [history, setHistory] = useState<Frame[]>([]);
  const [config, setConfig] = useState<ViewerConfig>({ ...defaults });
  const [draft, setDraft] = useState<ViewerConfig>({ ...defaults });
  const [status, setStatus] = useState<ConnectionStatus>({ state: 'offline', message: '尚未连接', retry_in_ms: null });
  const [power, setPower] = useState<KeepAwakeStatus>({ active: false, message: '正在请求屏幕常亮' });
  const [settings, setSettings] = useState(false), [error, setError] = useState(''), [busy, setBusy] = useState(false);
  const [now, setNow] = useState(performance.now()), [fullscreen, setFullscreen] = useState(native ? ((window as unknown as { __HUD_FULLSCREEN__?: boolean }).__HUD_FULLSCREEN__ ?? true) : false);
  useEffect(() => {
    let alive = true; let unsubscribe: (() => void) | undefined;
    const clock = setInterval(() => setNow(performance.now()), 1000);
    void (async () => {
      try {
        const dispose = await transport.subscribe({ sample: sample => { if (alive) { const arrived = performance.now(); setNow(arrived); setHistory(h => appendFrame(h, sample, arrived)); } }, status: s => { if (alive) setStatus(s); } });
        if (!alive) { dispose(); return; } unsubscribe = dispose;
        const loaded = await transport.load(); if (!alive) return;
        setConfig(loaded); setDraft(loaded);
        if (loaded.address && loaded.token) await transport.connect(loaded); else setSettings(true);
      } catch (e) { if (alive) { setError(String(e)); setSettings(true); } }
    })();
    return () => { alive = false; clearInterval(clock); unsubscribe?.(); };
  }, []);
  useEffect(() => {
    if (!native) return;
    let alive = true;
    const refresh = () => { void transport.power().then(s => { if (alive) setPower(s); }).catch(() => { if (alive) setPower({ active: false, message: '无法读取屏幕常亮状态' }); }); };
    refresh(); const timer = setInterval(refresh, 5000);
    return () => { alive = false; clearInterval(timer); };
  }, []);
  const latest = history[history.length - 1], sample = latest?.sample;
  const gpu = gpuFor(sample, config.gpu_id), network = networkFor(sample, config.network_id);
  const stale = !latest || now - latest.arrived > 5000 || status.state !== 'live';
  const age = latest ? Math.max(0, Math.floor((now - latest.arrived) / 1000)) : null;
  const colors = config.theme === 'light' ? { cpu: '#317c25', memory: '#0073b5', gpu: '#7f3db7', io: '#087e75' } : darkColors;
  const connectionText = !stale ? '实时' : ({ live: '数据过期', offline: '未连接', connecting: '连接中', reconnecting: '重连中', stale: '数据过期', authentication_failed: '令牌错误', incompatible_version: '协议不兼容' }[status.state] ?? status.message);
  const memoryPercent = percent(sample?.memory.used_bytes, sample?.memory.total_bytes);
  const openSettings = () => { setDraft({ ...config }); setError(''); setSettings(true); };
  const save = async () => {
    setBusy(true); setError('');
    try { await transport.save(draft); setConfig({ ...draft }); await transport.connect(draft); setSettings(false); }
    catch (e) { setError(String(e)); } finally { setBusy(false); }
  };
  const toggleFullscreen = async () => { try { await transport.fullscreen(!fullscreen); setFullscreen(!fullscreen); } catch (e) { setError(String(e)); setSettings(true); } };
  const toggleTheme = async () => {
    const next: ViewerConfig = { ...config, theme: config.theme === 'light' ? 'dark' : 'light' };
    try { await transport.save(next); setConfig(next); setDraft(d => ({ ...d, theme: next.theme })); }
    catch (e) { setError(String(e)); setSettings(true); }
  };
  useEffect(() => { document.documentElement.dataset.theme = config.theme; }, [config.theme]);
  return <div className="app" data-theme={config.theme} style={{ '--font-scale': config.font_scale } as CSSProperties}>
    <header className="topbar">
      <div className="brand"><span className="brand-symbol">P<span>▰</span></span><div>PERFORMANCE<span>REMOTE HUD</span></div></div>
      <button className="connection" aria-label={`连接设置：${connectionText}`} title={status.message} onClick={openSettings}><Icon name="connection"/><span className={`dot ${!stale ? 'live' : ''}`} /><span>{connectionText}</span><span className="hostname">{sample?.hostname ?? '等待主机'}</span></button>
      <div className="toolbar"><button className="icon-button" aria-label="切换全屏" onClick={() => void toggleFullscreen()}><Icon name="screen" /></button><button className="icon-button" aria-label={config.theme === 'light' ? '切换深色模式' : '切换浅色模式'} onClick={() => void toggleTheme()}><Icon name={config.theme === 'light' ? 'moon' : 'sun'} /></button></div>
    </header>
    <main className={`dashboard ${stale ? 'stale' : ''}`}>
      <section className="card cpu" style={{ '--accent': colors.cpu } as CSSProperties}>
        <div className="card-header"><div><Icon name="cpu"/><h2>CPU</h2></div><Temp value={sample?.cpu.temperature_c}/></div>
        <Reading value={sample?.cpu.usage_percent}/><p className="descriptor">处理器负载 <span>{sample?.cpu.cores.length ?? '—'} 核心</span></p>
        <Sparkline history={history} value={f => f.sample.cpu.usage_percent} color={colors.cpu} fixed now={now}/>
        <div className="cores">{Array.from({ length: sample?.cpu.cores.length ?? 8 }, (_, i) => <div key={i} title={`核心 ${i}: ${sample?.cpu.cores[i]?.toFixed(1) ?? '—'}%`}><span style={{ height: `${sample?.cpu.cores[i] ?? 0}%` }}/></div>)}</div>
        <div className="card-footer"><span>每核负载</span><span>60 秒趋势</span></div>
      </section>
      <section className="card memory" style={{ '--accent': colors.memory } as CSSProperties}>
        <div className="card-header"><div><Icon name="memory"/><h2>MEMORY</h2></div><span className="tag">RAM</span></div>
        <Reading value={memoryPercent}/><p className="descriptor">内存占用 <span>{bytes(sample?.memory.used_bytes)} / {bytes(sample?.memory.total_bytes)}</span></p>
        <Sparkline history={history} value={f => percent(f.sample.memory.used_bytes, f.sample.memory.total_bytes)} color={colors.memory} fixed now={now}/>
        <div className="memory-track"><span style={{ width: `${memoryPercent ?? 0}%` }}/></div><div className="card-footer"><span>已使用 / 总容量</span><span>60 秒趋势</span></div>
      </section>
      <section className="card gpu" style={{ '--accent': colors.gpu } as CSSProperties}>
        <div className="card-header"><div><Icon name="gpu"/><h2>GPU</h2></div><Temp value={gpu?.temperature_c}/></div>
        <Reading value={gpu?.usage_percent}/><p className="descriptor gpu-name" title={gpu?.name}>{gpu?.name ?? '等待显卡数据'}</p>
        <Sparkline history={history} value={f => f.sample.gpus.find(g => g.id === gpu?.id)?.usage_percent} color={colors.gpu} fixed now={now}/>
        <div className="gpu-detail"><span>显存</span><strong>{bytes(gpu?.memory_used_bytes)} <span>/ {bytes(gpu?.memory_total_bytes)}</span></strong></div>
        <div className="gpu-switch">{sample?.gpus.map(g => <button key={g.id} className={gpu?.id === g.id ? 'selected' : ''} onClick={() => { const next = { ...config, gpu_id: g.id }; setConfig(next); void transport.save(next).catch(e => { setError(String(e)); setSettings(true); }); }}>{g.vendor.toUpperCase()}<span className={`mini-dot ${g.state === 'active' ? 'active' : ''}`}/></button>)}{gpu?.state === 'suspended' && <span className="sleep-state">休眠</span>}</div>
      </section>
      <section className="card io network" style={{ '--accent': colors.io } as CSSProperties}>
        <div className="card-header"><div><Icon name="network"/><h2>NETWORK</h2></div><span className="device-name">{network?.id ?? '无默认网卡'}</span></div>
        <div className="io-layout"><div className="io-values"><div><span>↓ 接收</span><strong>{bytes(network?.rx_bytes_per_sec, true)}</strong></div><div><span>↑ 发送</span><strong>{bytes(network?.tx_bytes_per_sec, true)}</strong></div></div><Sparkline history={history} value={f => networkFor(f.sample, config.network_id)?.rx_bytes_per_sec} color={colors.io} now={now}/></div>
      </section>
      <section className="card io disk" style={{ '--accent': colors.io } as CSSProperties}>
        <div className="card-header"><div><Icon name="disk"/><h2>STORAGE</h2></div><span className="device-name">{sample?.disks.length ?? 0} 块物理磁盘</span></div>
        <div className="io-layout"><div className="io-values"><div><span>↓ 读取</span><strong>{bytes(totalRate(sample, 'read_bytes_per_sec'), true)}</strong></div><div><span>↑ 写入</span><strong>{bytes(totalRate(sample, 'write_bytes_per_sec'), true)}</strong></div></div><Sparkline history={history} value={f => totalRate(f.sample, 'read_bytes_per_sec')} color={colors.io} now={now}/></div>
      </section>
    </main>
    <footer className="statusbar"><span><span className="status-square"/> {stale ? '数据过期 / 等待连接' : '遥测正常'}{age != null && stale ? ` · ${age} 秒前更新` : ''}</span>{native && <span title={power.message}>{power.active ? '屏幕常亮' : '常亮待启用'}</span>}<span>{status.retry_in_ms ? `${(status.retry_in_ms / 1000).toFixed(1)} 秒后重试 · ` : ''}1 Hz · 60s BUFFER</span><span>PERFORMANCE HUD <b>01</b></span></footer>
    {settings && <div className="modal-backdrop"><section className="settings" role="dialog" aria-modal="true" aria-labelledby="settings-title">
      <div className="settings-header"><div><span className="eyebrow">CONNECTION / DISPLAY</span><h1 id="settings-title">连接你的性能主机</h1></div><button className="icon-button" aria-label="关闭设置" onClick={() => setSettings(false)}><Icon name="close"/></button></div>
      <p className="settings-description">在电脑运行 hud-agent，然后填写局域网地址与访问令牌。</p>
      <p className="settings-description" role="status">{status.message}</p>
      <form onSubmit={e => { e.preventDefault(); void save(); }}>
        <label>电脑地址<input autoCapitalize="off" autoCorrect="off" spellCheck={false} placeholder="192.168.1.10:47631" value={draft.address} onChange={e => setDraft({ ...draft, address: e.target.value })}/></label>
        <label>访问令牌<input type="password" autoComplete="off" placeholder="64 位访问令牌" value={draft.token} onChange={e => setDraft({ ...draft, token: e.target.value.trim() })}/></label>
        <div className="settings-grid"><label>显示显卡<select value={draft.gpu_id} onChange={e => setDraft({ ...draft, gpu_id: e.target.value })}><option value="">自动选择</option>{sample?.gpus.map(g => <option key={g.id} value={g.id}>{g.name}</option>)}</select></label><label>网络接口<select value={draft.network_id} onChange={e => setDraft({ ...draft, network_id: e.target.value })}><option value="">默认路由网卡</option>{sample?.networks.map(n => <option key={n.id} value={n.id}>{n.id}</option>)}</select></label></div>
        <label>外观<select value={draft.theme} onChange={e => setDraft({ ...draft, theme: e.target.value as ViewerConfig['theme'] })}><option value="dark">深色模式</option><option value="light">浅色模式</option></select></label>
        <label className="slider-label">字号 <span>{Math.round(draft.font_scale * 100)}%</span><input type="range" min="0.8" max="1.5" step="0.05" value={draft.font_scale} onChange={e => setDraft({ ...draft, font_scale: Number(e.target.value) })}/></label>
        {error && <p className="form-error" role="alert">{error}</p>}
        <div className="settings-actions"><button type="button" className="secondary" onClick={() => void transport.disconnect().then(() => setSettings(false))}>断开</button><button className="primary" disabled={busy}>{busy ? '连接中…' : '保存并连接'}<span>↗</span></button></div>
      </form>
      {native && <p className={power.active ? 'settings-description' : 'form-error'} role="status">{power.message}</p>}
      <div className="settings-bottom"><span>{native ? '原生 Wayland · Tauri 2' : '浏览器预览 · 令牌仅保存于本次会话'}</span><button onClick={() => void transport.exit()}><Icon name="power"/>{native ? '退出应用' : '停止预览'}</button></div>
    </section></div>}
  </div>;
}
