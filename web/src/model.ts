import type { Sample, ViewerConfig } from './protocol';
export const defaults: ViewerConfig = { address: '', token: '', font_scale: 1, theme: 'dark', gpu_id: '', network_id: '' };
export type Frame = { sample: Sample; arrived: number };
export function appendFrame(history: Frame[], sample: Sample, arrived: number): Frame[] {
  const last = history[history.length - 1];
  if (last?.sample.session_id === sample.session_id && sample.sequence <= last.sample.sequence) return history;
  const sameSession = last?.sample.session_id === sample.session_id ? history : [];
  return [...sameSession.filter(frame => arrived - frame.arrived <= 60000), { sample, arrived }].slice(-241);
}
export function percent(used: number | null | undefined, total: number | null | undefined) {
  return used != null && total != null && total > 0 ? Math.min(100, Math.max(0, used / total * 100)) : null;
}
export function bytes(value: number | null | undefined, rate = false): string {
  if (value == null || !Number.isFinite(value)) return '—';
  const units = rate ? ['B/s', 'KiB/s', 'MiB/s', 'GiB/s'] : ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let n = Math.max(0, value), i = 0;
  while (n >= 1024 && i < units.length - 1) { n /= 1024; i++; }
  return `${n.toFixed(i > 0 ? 1 : 0)} ${units[i]}`;
}
export function totalRate(sample: Sample | undefined, key: 'read_bytes_per_sec' | 'write_bytes_per_sec'): number | null {
  const values = sample?.disks.map(d => d[key]);
  if (!values?.length || values.some(v => v == null)) return null;
  return values.reduce<number>((sum, value) => sum + value!, 0);
}
export function networkFor(sample: Sample | undefined, id: string) {
  return sample?.networks.find(n => id ? n.id === id : n.is_default);
}
export function gpuFor(sample: Sample | undefined, id: string) {
  return sample?.gpus.find(g => g.id === id) ?? sample?.gpus.find(g => g.vendor === 'nvidia') ?? sample?.gpus[0];
}
export function retryDelay(attempt: number, random = Math.random()) {
  return Math.round([1000, 2000, 4000, 8000, 16000, 30000][Math.min(5, attempt)] * (0.85 + Math.max(0, Math.min(1, random)) * 0.3));
}
export function normalizeAddress(address: string) {
  if (!address.trim()) throw new Error('请输入电脑地址');
  const url = new URL(address.includes('://') ? address.trim() : `ws://${address.trim()}`);
  if (!['http:', 'https:', 'ws:', 'wss:'].includes(url.protocol) || url.username || url.password || url.search || url.hash || !['/', '/ws'].includes(url.pathname)) throw new Error('请输入不含账户或参数的电脑地址');
  const secure = ['https:', 'wss:'].includes(url.protocol);
  if (!secure && !url.port) url.port = '47631';
  url.protocol = secure ? 'wss:' : 'ws:'; url.pathname = '/ws';
  return url.toString();
}
