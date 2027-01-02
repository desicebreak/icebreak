#!/usr/bin/env python3
"""Measure whether a picker's pictures play at their own frame rates.

  testing/measure_gifs.py run OUT_FOLDER [--pass fast|human|rest|steady ...] [--name NAME] [--seed N]
                          [--stall MS] [--relaunch] [--room NAME] [--list favorites|emoji|stickers]
  testing/measure_gifs.py report LOG...

`run` drives a scripts/ui-session that is already running with --discord, and
prints each pass's report. It takes no picture of the window: Icebreak's own
control, `gifs meter`, writes for every frame the display showed when it was
shown, where the list was, and which of its frames each GIF in sight had.
Icebreak draws without pause while it's measured. --relaunch starts Icebreak
again first and opens the list for the first pass as soon as --room is
open, with their files out of the page cache: a cold start.

What counts, for a GIF in sight, from the frame that brings it into the view
to the one that takes it out:
  late      one of its frames stays longer than its own delay and a refresh
            and a half of the display: one for landing between two refreshes,
            half for jitter
  skipped   it goes on by more than one frame, so one was never shown
  ratio     how many times it changed frame, of how many it had to: as often
            as its delays say in that time, less a refresh and a half, had the
            first frame just begun
  blank     it has no picture at all: none is decoded, or no tile is built
A GIF dips if any of its frames was late or skipped, or its ratio is under 1.
Nothing is left out for being short, just arrived or mid-scroll.
"""
import argparse
import collections
import json
import os
from pathlib import Path
import random
import statistics
import subprocess
import threading
import time

ROOT = Path(__file__).resolve().parent.parent
STATE = ROOT / '.local/ui-session'


def percentile(values, share):
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * share))] if values else 0


def read(path):
    gifs, frames = {}, []
    for line in Path(path).read_text().splitlines():
        kind, *rest = line.split(' ')
        if kind == 'G':
            gifs[int(rest[0])] = (int(rest[1]), [int(delay) for delay in rest[2].split(',')])
        elif kind == 'F':
            at, polled, top, tall = int(rest[0]) / 1e3, int(rest[1]) / 1e3, float(rest[2]), float(rest[3])
            tiles = {}
            for tile in rest[4:]:
                index, shows = tile.split(':')
                tiles[int(index)] = shows if shows in 'bsu' else int(shows)
            # Several notes of one shown frame: the last is the one drawn.
            if frames and abs(frames[-1][0] - at) < .05:
                frames.pop()
            frames.append((at, top, tall, tiles, polled))
    return gifs, frames


class Gif:
    def __init__(self):
        self.changes = self.expected = self.late = self.skipped = self.on_screen = 0
        self.worst_late = 0.

    def span(self, seen, delays, plays, slack):
        """`seen`: (time, frame) at each display frame of one stay in view."""
        begin, end = seen[0][0], seen[-1][0]
        self.on_screen += end - begin
        since, frame = seen[0]
        holds = []
        for at, shows in seen[1:]:
            if shows != frame:
                holds.append((frame, at - since))
                self.changes += 1
                self.skipped += (shows - frame) % len(delays) - 1
                since, frame = at, shows
        holds.append((frame, end - since))
        for frame, held in holds:
            # One that plays so many times keeps its last frame.
            if plays and frame == len(delays) - 1:
                continue
            over = held - delays[frame] - slack
            if over > 0:
                self.late += 1
                self.worst_late = max(self.worst_late, over + slack)
        left, frame = end - begin - slack, seen[0][1]
        while left >= delays[frame]:
            if plays and frame == len(delays) - 1:
                break
            left -= delays[frame]
            frame = (frame + 1) % len(delays)
            self.expected += 1

    @property
    def ratio(self):
        return min(1., self.changes / self.expected) if self.expected else 1.


def report(path):
    plays, frames = read(path)
    gaps = [b[0] - a[0] for a, b in zip(frames, frames[1:])]
    # The display's own period: what the quickest two frames were apart,
    # however slowly most came.
    refresh = min((gap for gap in gaps if gap > 2), default=1000 / 60)
    slack = refresh * 1.5
    gifs = collections.defaultdict(Gif)
    blank = collections.Counter()
    empty = {'b': set(), 'u': set()}
    longest_blank = collections.Counter()
    blank_run = {}
    open_spans = {}
    stills = set()

    def close(index):
        gifs[index].span(open_spans.pop(index), plays[index][1], plays[index][0], slack)

    for number, (at, _, _, tiles, _) in enumerate(frames):
        gap = gaps[number] if number < len(gaps) else 0
        for index in [index for index in open_spans if not isinstance(tiles.get(index), int)]:
            close(index)
        for index, shows in tiles.items():
            if shows in ('b', 'u'):
                empty[shows].add(index)
                blank[index] += gap
                blank_run[index] = blank_run.get(index, 0) + gap
                longest_blank[index] = max(longest_blank[index], blank_run[index])
                continue
            blank_run.pop(index, None)
            if shows == 's':
                stills.add(index)
            else:
                open_spans.setdefault(index, []).append((at, shows))
    for index in list(open_spans):
        close(index)
    dips = {index: gif for index, gif in gifs.items() if gif.late or gif.skipped or gif.ratio < 1}
    ratios = {index: gif.ratio for index, gif in gifs.items() if gif.expected}
    shown = [len(tiles) for _, _, _, tiles, _ in frames]
    expected = sum(gif.expected for gif in gifs.values())
    return {
        'seconds': round((frames[-1][0] - frames[0][0]) / 1e3, 1),
        'display_ms': round(refresh, 2),
        'list_scrolled_px': round(sum(abs(b[1] - a[1]) for a, b in zip(frames, frames[1:]))),
        'moving_gifs_seen': len(gifs), 'stills_seen': len(stills),
        'tiles_at_once': f'{statistics.median(shown):.0f} (most {max(shown)})',
        'gifs_dipping': len(dips),
        'gifs_under_their_rate': sum(ratio < 1 for ratio in ratios.values()),
        'worst_ratio': round(min(ratios.values(), default=1), 3),
        'median_ratio': round(statistics.median(ratios.values()), 3) if ratios else 1,
        'frames_due': expected, 'frames_shown': sum(gif.changes for gif in gifs.values()),
        'frames_late': sum(gif.late for gif in gifs.values()),
        'frames_skipped': sum(gif.skipped for gif in gifs.values()),
        'worst_late_ms': round(max((gif.worst_late for gif in gifs.values()), default=0), 1),
        'blank_tiles': len(blank), 'blank_for_no_picture': len(empty['b']), 'blank_for_no_tile': len(empty['u']), 'blank_longest_ms': round(max(longest_blank.values(), default=0)),
        'blank_tile_seconds': round(sum(blank.values()) / 1e3, 2),
        'ui_ms': {'p50': round(percentile(gaps, .5), 2), 'p95': round(percentile(gaps, .95), 2),
                  'p99': round(percentile(gaps, .99), 2), 'max': round(max(gaps), 1)},
        'ui_over_60hz_%': round(100 * sum(gap > 1000 / 60 + 1 for gap in gaps) / len(gaps), 2),
        'ui_over_refresh_%': round(100 * sum(gap > slack for gap in gaps) / len(gaps), 2),
    }


def do(*commands):
    subprocess.run([ROOT / 'scripts/ui-session', 'do', *commands], check=True, stdout=subprocess.DEVNULL)


def control(line, wait=.8):
    with (STATE / 'window-control').open('a') as file:
        file.write(line + '\n')
    time.sleep(wait)


def scripted(kind, seed, stall):
    """The pass's input, as scripts/ui-session's own commands."""
    chance = random.Random(seed)
    steps = []
    if kind == 'fast':
        for _ in range(2):
            steps += ['wheel 60 .6', 'sleep .3', 'wheel 90 .5', 'sleep .2', 'fling 9000 .5', 'sleep .6',
                      'fling 14000 .4', 'sleep .5', 'wheel -80 .5', 'sleep .2', 'fling -12000 .4', 'sleep .5',
                      'fling -16000 .4', 'sleep .6', 'jump 1', 'sleep .7', 'jump 0', 'sleep .7', 'jump .5', 'sleep .7',
                      'jump .25', 'sleep .7', 'jump .8', 'sleep .7', 'scroll 20000 1.5', 'scroll -30000 1.5', 'sleep .5']
    elif kind == 'human':
        for _ in range(60):
            if chance.random() < .15:
                steps.append(f'wheel -{chance.randint(1, 3)} .2')
            elif chance.random() < .3:
                steps.append(f'fling {chance.randint(200, 600)} {chance.uniform(.12, .3):.2f}')
            else:
                steps.append(f'wheel {chance.randint(2, 5)} {chance.uniform(.15, .5):.2f}')
            steps.append(f'sleep {chance.uniform(.25, .8):.2f}')
    elif kind == 'rest':
        steps = ['sleep 15']
    elif kind == 'steady':
        steps = ['scroll 16000 20', 'sleep .5', 'scroll -16000 20']
    return steps


def memory(pid):
    status = dict(line.split(':', 1) for line in Path(f'/proc/{pid}/status').read_text().splitlines())
    return {key: int(status[key].split()[0]) / 1000 for key in ('RssAnon', 'RssShmem', 'VmSwap')}


def cpu(pid):
    fields = Path(f'/proc/{pid}/stat').read_text().rsplit(')', 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf('SC_CLK_TCK')


def run(args):
    args.out.mkdir(mode=0o700, parents=True, exist_ok=True)
    if args.relaunch:
        for kept in (STATE / 'data/discord-gifs').iterdir():
            with kept.open('rb') as file:
                os.posix_fadvise(file.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)
        subprocess.run([ROOT / 'scripts/ui-session', 'relaunch'], check=True, stdout=subprocess.DEVNULL)
        do('key ctrl+k', 'sleep .3', f'type {args.room}', 'sleep .3', 'key enter', 'sleep .3')
    pid = int((STATE / 'icebreak.pid').read_text())
    for number, kind in enumerate(args.passes or ['fast', 'human']):
        width, height = map(int, args.size.split('x'))
        do(f'move {width - 400} {height - 300}')
        cold = args.relaunch and number == 0
        if not cold:
            control(f'gifs {args.list}')
            control('gifs jump 0')
        if args.stall:
            control(f'gifs stall {args.stall}')
        before, samples, done = memory(pid), [], threading.Event()

        def sample():
            while not done.wait(.25):
                samples.append(memory(pid))
        control(f'gifs meter start\ngifs {args.list}' if cold else 'gifs meter start')
        used, began = cpu(pid), time.monotonic()
        thread = threading.Thread(target=sample)
        thread.start()
        for step in scripted(kind, args.seed, args.stall):
            if step.startswith('jump'):
                control('gifs ' + step, .6)
            else:
                do(step)
        used, took = cpu(pid) - used, time.monotonic() - began
        done.set()
        thread.join()
        log = args.out / f'{args.name}-{kind}.log'
        control(f'gifs meter {log.resolve()}', 1.5)
        if args.stall:
            control('gifs stall 0')
        result = report(log)
        result['cpu_%_of_a_core'] = round(100 * used / took)
        own = [sample['RssAnon'] + sample['VmSwap'] for sample in samples]
        result['own_memory_mb'] = {'before': round(before['RssAnon'] + before['VmSwap']), 'most': round(max(own)),
                                   'after': round(own[-1])}
        (args.out / f'{args.name}-{kind}.json').write_text(json.dumps(result, indent=1) + '\n')
        print(f'== {args.name} {kind}')
        print(json.dumps(result, indent=1), flush=True)


parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
actions = parser.add_subparsers(dest='action', required=True)
running = actions.add_parser('run')
running.add_argument('out', type=Path)
running.add_argument('--pass', dest='passes', action='append', choices=['fast', 'human', 'rest', 'steady'])
running.add_argument('--name', default='gifs')
running.add_argument('--seed', type=int, default=1)
running.add_argument('--size', default='1120x760', help="the session's --size")
running.add_argument('--stall', type=int, default=0, metavar='MS',
                     help="hold the window's thread this long at every frame, to see the meter tell it")
running.add_argument('--relaunch', action='store_true')
running.add_argument('--list', default='favorites', choices=['favorites', 'emoji', 'stickers'])
running.add_argument('--room', default='general', help='a room the switcher finds, to open after --relaunch')
reporting = actions.add_parser('report')
reporting.add_argument('logs', nargs='+')
args = parser.parse_args()
if args.action == 'run':
    run(args)
else:
    for log in args.logs:
        print(log, json.dumps(report(log), indent=1))
