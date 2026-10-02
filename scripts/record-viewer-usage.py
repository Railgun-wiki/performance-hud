#!/usr/bin/env python3
"""Record a HUD process tree on the phone without extra Python dependencies."""
import argparse
import csv
import os
import time
from datetime import datetime, timezone
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--pid', type=int, required=True, help='PID of performance-hud')
parser.add_argument('--duration', type=float, default=1800, help='Seconds, default 30 minutes')
parser.add_argument('--interval', type=float, default=10)
parser.add_argument('--output', type=Path, default=Path('hud-usage.csv'))
args = parser.parse_args()
if args.duration < 0 or args.interval <= 0:
    parser.error('duration must be nonnegative and interval positive')
clock_ticks = os.sysconf('SC_CLK_TCK')
previous = {}
started = time.monotonic()
with args.output.open('w', newline='') as out:
    writer = csv.writer(out)
    writer.writerow(['utc', 'elapsed_s', 'pid', 'process', 'cpu_percent_one_core', 'rss_kib', 'pss_kib'])
    while True:
        now = time.monotonic()
        records = {}
        for path in Path('/proc').iterdir():
            if not path.name.isdigit():
                continue
            try:
                stat = (path / 'stat').read_text()
                end = stat.rindex(')')
                fields = stat[end + 2:].split()
                records[int(path.name)] = (int(fields[1]), stat[stat.index('(') + 1:end], int(fields[11]) + int(fields[12]), int(fields[21]), path)
            except (OSError, ValueError, IndexError):
                continue
        if args.pid not in records:
            print('HUD process exited; recording stopped.')
            break
        pids = {args.pid}
        while True:
            children = {pid for pid, r in records.items() if r[0] in pids}
            if children.issubset(pids):
                break
            pids.update(children)
        for pid in sorted(pids):
            _, name, ticks, rss_pages, path = records[pid]
            old = previous.get(pid)
            cpu = (ticks - old[0]) / clock_ticks / (now - old[1]) * 100 if old and now > old[1] and ticks >= old[0] else ''
            pss = ''
            try:
                pss = next(line.split()[1] for line in (path / 'smaps_rollup').read_text().splitlines() if line.startswith('Pss:'))
            except (OSError, StopIteration):
                pass
            writer.writerow([datetime.now(timezone.utc).isoformat(), round(now - started, 2), pid, name, round(cpu, 2) if cpu != '' else '', rss_pages * os.sysconf('SC_PAGE_SIZE') // 1024, pss])
            previous[pid] = (ticks, now)
        previous = {pid: v for pid, v in previous.items() if pid in pids}
        out.flush()
        remaining = args.duration - (time.monotonic() - started)
        if remaining <= 0:
            break
        time.sleep(min(args.interval, remaining))
