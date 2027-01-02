#!/usr/bin/env python3
"""Finds what made a phone's late frames late.

  testing/phone_profile.py FILE LIBRARY [MS]

FILE is a simpleperf recording of the app (`simpleperf record --app … -g`), and
LIBRARY the build's own libicebreak_mobile.so, which has the function names the
installed one lacks. The main thread's samples are cut into frames, and the
functions of those that ran for MS or longer (6) are counted, beside all of
them. Needs the NDK's simpleperf folder in SIMPLEPERF.
"""
import bisect
import os
import re
import subprocess
import sys
from collections import Counter

folder = os.environ['SIMPLEPERF']
sys.path.insert(0, folder)
from simpleperf_report_lib import ReportLib  # noqa: E402

recording, library = sys.argv[1:3]
slow_ms = float(sys.argv[3]) if len(sys.argv) > 3 else 6

names = []
listed = subprocess.run(['nm', '-C', '--defined-only', '-n', library], capture_output=True, text=True).stdout
for line in listed.splitlines():
    at, kind, name = line.split(' ', 2)
    if kind in 'tTwW':
        names.append((int(at, 16), re.sub(r'::h[0-9a-f]{16}$', '', name)))
starts = [at for at, _ in names]


def name(symbol):
    if 'libicebreak_mobile' in symbol.dso_name:
        found = bisect.bisect_right(starts, symbol.vaddr_in_file) - 1
        return names[found][1] if found >= 0 else '?'
    return symbol.symbol_name


lib = ReportLib()
lib.SetRecordFile(recording)
frames, last = [], 0
while sample := lib.GetNextSample():
    if sample.pid != sample.tid:
        continue
    chain = lib.GetCallChainOfCurrentSample()
    stack = [lib.GetSymbolOfCurrentSample()] + [chain.entries[i].symbol for i in range(chain.nr)]
    stack = [name(symbol) for symbol in stack]
    # A gap of a millisecond is the thread asleep: a frame is what's between.
    if not frames or sample.time - last > 1_000_000:
        frames.append([sample.time, sample.time, []])
    last = frames[-1][1] = sample.time
    frames[-1][2].append((sample.period, stack))

slow = [frame for frame in frames if (frame[1] - frame[0]) / 1e6 >= slow_ms]
print(f'{len(frames)} runs of the main thread, {len(slow)} of {slow_ms} ms or longer')
print('longest:', ', '.join(f'{(f[1] - f[0]) / 1e6:.1f}' for f in sorted(frames, key=lambda f: f[0] - f[1])[:20]))
for title, chosen in ('the late ones', slow), ('all', frames):
    total, within, own = 0, Counter(), Counter()
    for _, _, samples in chosen:
        for period, stack in samples:
            total += period
            own[stack[0]] += period
            within.update({fn: period for fn in set(stack)})
    print(f'\n== {title}: share of time within')
    for fn, period in within.most_common(140):
        if period / total < .97:
            print(f'{period / total:6.1%}  {fn[:150]}')
    print(f'\n== {title}: own time')
    for fn, period in own.most_common(25):
        print(f'{period / total:6.1%}  {fn[:150]}')
