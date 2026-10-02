import { describe, it, expect } from 'vitest';
import { appendFrame, bytes, defaults, networkFor, normalizeAddress, percent, retryDelay, totalRate } from './model';
import example from '../../schemas/example.json';
import type { Sample } from './protocol';
const sample = (seq: number, session = 'test'): Sample => ({ ...example.sample, sequence: seq, session_id: session });
describe('telemetry model', () => {
  it('holds a bounded 60 second window and ignores duplicates', () => { let h = appendFrame([], sample(0), 0); h = appendFrame(h, sample(1), 61000); expect(h).toHaveLength(1); expect(appendFrame(h, sample(1), 62000)).toBe(h); expect(appendFrame(h, sample(0, 'new'), 62000)).toHaveLength(1); });
  it('does not convert missing data to zero', () => { expect(bytes(null)).toBe('—'); expect(percent(null, 100)).toBeNull(); expect(percent(10, 0)).toBeNull(); expect(totalRate(undefined, 'read_bytes_per_sec')).toBeNull(); expect(bytes(1024, true)).toBe('1.0 KiB/s'); });
  it('only uses the selected or default route interface', () => { expect(networkFor(sample(0), '')?.id).toBe('wlan0'); expect(networkFor(sample(0), 'missing')).toBeUndefined(); });
  it('does not silently sum partially missing disk counters', () => { const s=sample(0); s.disks = [...s.disks, { id: 'missing', read_bytes_per_sec: null, write_bytes_per_sec: null }]; expect(totalRate(s, 'read_bytes_per_sec')).toBeNull(); });
  it('normalizes endpoints and bounds retry', () => { expect(normalizeAddress('192.168.1.2')).toBe('ws://192.168.1.2:47631/ws'); expect(() => normalizeAddress('ws://pc/ws?token=x')).toThrow(); expect(retryDelay(0, .5)).toBe(1000); expect(retryDelay(20, .5)).toBe(30000); expect(defaults.font_scale).toBe(1); });
});
