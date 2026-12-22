#!/usr/bin/env python3
"""Measure Linux's Vulkan Video encoder settings against NVIDIA's NVENC.

Makes its own pictures (text scrolling, a still screen being typed into, a
window moving, a game-like scene), encodes them with the `vulkan_encode`
example of icebreak-media-hw and with FFmpeg's NVENC at p4, and reports either
quality (VMAF, PSNR, SSIM, bits spent, frame sizes) or, with `--timing`, the
time each picture takes, paced as a share sends them.

A config is `vk`, or `vk:` and the example's settings (`vk:level=2,vbr`), or
`nvenc:ll` and `nvenc:ull`. docs/measurements/README.md says how to run it.
"""
import argparse
import concurrent.futures
import json
import math
import os
import re
import shutil
import statistics
import subprocess
import tempfile
import threading
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
parser.add_argument('configs', nargs='+')
parser.add_argument('--work', type=Path, required=True, help='pictures and streams go here; about 8 GB a clip')
parser.add_argument('--encoder', type=Path, default=Path('target/measure/examples/vulkan_encode'))
parser.add_argument('--node', default='/dev/dri/renderD128', help="NVIDIA's render node")
parser.add_argument('--ffmpeg', type=Path, default=Path(shutil.which('ffmpeg') or 'ffmpeg'),
                    help='an FFmpeg with NVENC and libvmaf, its ffprobe beside it')
parser.add_argument('--libraries', help="the encoder's LD_LIBRARY_PATH: the Nix shell's")
parser.add_argument('--clips', default='scroll,still,window,game')
parser.add_argument('--sizes', default='1920x1080,2560x1440')
parser.add_argument('--rates', default='9000', help='kbit/s, comma separated')
parser.add_argument('--codecs', default='h264,h265,av1')
parser.add_argument('--frames', type=int, default=300)
parser.add_argument('--fps', type=int, default=60)
parser.add_argument('--font', type=Path, help="a monospace TrueType font; fontconfig's by default")
parser.add_argument('--timing', action='store_true', help='time paced runs, one at a time, instead')
parser.add_argument('--repeat', type=int, default=3, help='timed runs of each')
parser.add_argument('--jobs', type=int, default=4, help='quality runs at once')
parser.add_argument('--subsample', type=int, default=1, help='score one picture in so many, to sweep faster')
parser.add_argument('--output', type=Path, required=True, help='results, a JSON line each, appended')
args = parser.parse_args()
args.work.mkdir(parents=True, exist_ok=True)
if not args.font:
    args.font = Path(subprocess.check_output(['fc-match', '-f', '%{file}', 'monospace'], text=True))

WORDS = ('the quick brown fox jumps over a lazy dog while packets arrive late and the '
         'encoder keeps every frame short fn let mut self return async await match Some '
         'None Ok Err struct impl for in if else 1280 0x1f buffer stream').split()
COLOURS = [(219, 222, 225), (148, 155, 164), (88, 101, 242), (87, 242, 135), (254, 231, 92), (235, 69, 158)]


def text_page(width, height, scale, seed):
    """A dark page of chat and code, `width` by `height`."""
    random = np.random.default_rng(seed)
    page = Image.new('RGB', (width, height), (49, 51, 56))
    draw = ImageDraw.Draw(page)
    font = ImageFont.truetype(str(args.font), round(15 * scale))
    line = round(22 * scale)
    for row in range(height // line):
        x = round(16 * scale)
        if row % 14 == 0:
            draw.ellipse((x, row * line, x + 2 * line - 4, row * line + 2 * line - 4),
                         fill=tuple(int(v) for v in random.integers(60, 230, 3)))
        x += round(56 * scale)
        if row % 14 >= 8:
            draw.rectangle((x - 8, row * line, width - round(40 * scale), (row + 1) * line), fill=(30, 31, 34))
        for _ in range(int(random.integers(2, 14))):
            word = WORDS[int(random.integers(len(WORDS)))]
            colour = COLOURS[int(random.integers(len(COLOURS)))] if row % 14 >= 8 else COLOURS[row % 14 == 0]
            draw.text((x, row * line + 2), word, font=font, fill=colour)
            x += int(font.getlength(word + ' '))
    return np.asarray(page)


def desktop(width, height):
    """A wallpaper: a gradient with soft discs."""
    y, x = np.mgrid[0:height, 0:width].astype(np.float32)
    picture = np.stack([30 + 60 * x / width, 40 + 50 * y / height, 90 + 80 * (x + y) / (width + height)], -1)
    for cx, cy, r, colour in [(.2, .7, .3, (200, 90, 60)), (.75, .25, .22, (60, 170, 150)), (.6, .85, .15, (220, 190, 80))]:
        disc = np.clip(1 - np.hypot(x - cx * width, y - cy * height) / (r * width), 0, 1)[..., None]
        picture += disc * (np.array(colour, np.float32) - picture)
    return picture.astype(np.uint8)


def scroll(width, height, frames):
    scale = height / 1080
    page = text_page(width, height * 4, scale, 1)
    offset = 0
    for index in range(frames):
        # A second of scrolling, then half a second read.
        if index % 90 < 60:
            offset += round(6 * scale)
        yield page[offset:offset + height].copy()


def still(width, height, frames):
    scale = height / 1080
    base = Image.fromarray(desktop(width, height))
    page = Image.fromarray(text_page(width * 3 // 4, height * 3 // 4, scale, 2))
    base.paste(page, (width // 8, height // 10))
    draw = ImageDraw.Draw(base)
    font = ImageFont.truetype(str(args.font), round(15 * scale))
    typed = 'the stream holds no frame back and sends each one as it is made ' * 4
    x, y = width // 8 + round(72 * scale), height // 10 + height * 3 // 4 + round(12 * scale)
    box = (x, y, width * 7 // 8, y + round(24 * scale))
    for index in range(frames):
        draw.rectangle(box, fill=(56, 58, 64))
        draw.text((x, y + 2), typed[:index // 6], font=font, fill=COLOURS[0])
        if index // 30 % 2 == 0:
            cursor = x + int(font.getlength(typed[:index // 6]))
            draw.rectangle((cursor, y + 3, cursor + round(2 * scale), box[3] - 3), fill=(255, 255, 255))
        draw.rectangle((width - round(120 * scale), 0, width, round(26 * scale)), fill=(20, 20, 24))
        draw.text((width - round(100 * scale), 4), f'12:00:{index // 60:02}', font=font, fill=COLOURS[0])
        yield np.asarray(base).copy()


def window(width, height, frames):
    scale = height / 1080
    base = desktop(width, height)
    face = text_page(width // 2, height // 2, scale, 3).copy()
    face[:round(30 * scale)] = (32, 34, 37)
    for index in range(frames):
        t = index / 60
        x = int((width - width // 2) * (.5 + .5 * math.sin(2.1 * t)))
        y = int((height - height // 2) * (.5 + .5 * math.sin(3.3 * t + 1)))
        picture = base.copy()
        picture[y:y + height // 2, x:x + width // 2] = face
        yield picture


def noise(size, seed, octaves=7):
    random = np.random.default_rng(seed)
    total = np.zeros((size, size), np.float32)
    for octave in range(octaves):
        cells = 4 << octave
        grid = Image.fromarray((random.random((cells, cells)) * 255).astype(np.uint8))
        total += np.asarray(grid.resize((size, size), Image.BICUBIC), np.float32) / (1.6 ** octave)
    total -= total.min()
    return total / total.max()


def game(width, height, frames):
    """A camera running over textured ground under a cloudy sky, turning,
    past moving shapes, with sparks and a fixed overlay."""
    random = np.random.default_rng(4)
    detail, patches = noise(1024, 5), noise(1024, 6, 4)
    ground = np.stack([50 + 150 * detail * patches + 40 * patches, 60 + 130 * detail, 30 + 90 * detail * (1 - patches)], -1)
    mips = [ground.clip(0, 255).astype(np.uint8)]
    while len(mips) < 6:
        m = mips[-1].astype(np.uint16)
        mips.append(((m[0::2, 0::2] + m[1::2, 0::2] + m[0::2, 1::2] + m[1::2, 1::2]) // 4).astype(np.uint8))
    clouds = noise(1024, 7)
    horizon = height * 2 // 5
    focal = width * .7
    rows = np.arange(1, height - horizon, dtype=np.float32)
    depth = 1.6 * focal / rows
    columns = np.arange(width, dtype=np.float32) - width / 2
    level = np.clip(np.log2(np.maximum(depth * 90 / focal, 1)), 0, 5).astype(int)
    shapes = [(random.uniform(-14, 14), random.uniform(3, 60), random.uniform(.4, 1.6),
               random.integers(40, 255, 3), random.uniform(-3, 3)) for _ in range(40)]
    skin = (noise(256, 8) * 130 + 60).astype(np.float32)
    sparks = random.random((600, 3))
    font = ImageFont.truetype(str(args.font), round(28 * height / 1080))
    for index in range(frames):
        t = index / 60
        yaw = .6 * math.sin(.9 * t) + .15 * math.sin(4.3 * t)
        forward, side = 9 * t, 2 * math.sin(1.7 * t)
        picture = np.empty((height, width, 3), np.uint8)
        sky_x = ((np.arange(width) + yaw * focal) * .5).astype(int) % 1024
        sky_y = (np.arange(horizon + 1) * .9).astype(int) % 1024
        c = clouds[sky_y[:, None], sky_x[None, :]]
        picture[:horizon + 1] = np.stack([90 + 150 * c, 140 + 100 * c, 215 + 40 * c], -1).astype(np.uint8)
        cos, sin = math.cos(yaw), math.sin(yaw)
        for mip in range(6):
            chosen = np.nonzero(level == mip)[0]
            if not len(chosen):
                continue
            z = depth[chosen][:, None]
            x = columns[None, :] * z / focal
            wx = (x * cos + z * sin + side) * 80
            wz = (-x * sin + z * cos + forward) * 80
            size = 1024 >> mip
            u = (wx.astype(np.int32) >> mip) % size
            v = (wz.astype(np.int32) >> mip) % size
            shade = np.clip(1.15 - z / 140, .45, 1)[..., None]
            picture[horizon + 1 + chosen] = (mips[mip][v, u] * shade).astype(np.uint8)
        placed = []
        for x, z, size, colour, drift in shapes:
            z = (z - 9 * t) % 60 + 2
            x = x + drift * math.sin(1.3 * t + drift) - side
            cx, cz = x * math.cos(-yaw) + z * math.sin(-yaw), -x * math.sin(-yaw) + z * math.cos(-yaw)
            if cz > 1.5:
                placed.append((cz, cx, size, colour))
        for z, x, size, colour in sorted(placed, key=lambda s: -s[0]):
            half = int(size * focal / z / 2)
            cx, bottom = int(width / 2 + x * focal / z), int(horizon + 1.6 * focal / z)
            left, right = max(cx - half, 0), min(cx + half, width)
            top, low = max(bottom - 2 * half, 0), min(bottom, height)
            if right <= left or low <= top or half < 2:
                continue
            u = (np.arange(left, right) - cx + half) * 255 // (2 * half)
            v = (np.arange(top, low) - bottom + 2 * half) * 255 // (2 * half)
            body = skin[v[:, None], u[None, :]][..., None] * (colour / 190)[None, None, :]
            inside = (((u - 128) / 128.) ** 2)[None, :] + (((v - 128) / 128.) ** 2)[:, None] < 1
            picture[top:low, left:right][inside] = body.clip(0, 255).astype(np.uint8)[inside]
        for px, py, speed in sparks:
            x = int((px * width + speed * 900 * t) % (width - 4))
            y = int((py * height + (1 + speed) * 500 * t) % (height - 4))
            picture[y:y + 3, x:x + 3] = (255, 220, 120)
        hud = Image.fromarray(picture)
        draw = ImageDraw.Draw(hud)
        draw.rectangle((40, height - 90, 40 + width // 5, height - 60), outline=(255, 255, 255), width=3)
        draw.rectangle((44, height - 86, 44 + int(width // 5 * (.5 + .4 * math.sin(t))), height - 64), fill=(220, 50, 60))
        draw.text((40, 30), f'SCORE {index * 37:07}   {int(60 + 5 * math.sin(t))} FPS', font=font, fill=(255, 255, 255))
        yield np.asarray(hud)


CLIPS = {'scroll': scroll, 'still': still, 'window': window, 'game': game}


def nv12(rgb):
    """The NV12 the encoder's convert pass makes of `rgb` (convert.wgsl)."""
    c = rgb.astype(np.float32) / 255
    r, g, b = c[..., 0], c[..., 1], c[..., 2]
    luma = np.clip(16 + 65.481 * r + 128.553 * g + 24.966 * b + .5, 0, 255).astype(np.uint8)
    quads = (c[0::2, 0::2] + c[1::2, 0::2] + c[0::2, 1::2] + c[1::2, 1::2]) / 4
    r, g, b = quads[..., 0], quads[..., 1], quads[..., 2]
    u = np.clip(128 - 37.797 * r - 74.203 * g + 112 * b + .5, 0, 255).astype(np.uint8)
    v = np.clip(128 + 112 * r - 93.786 * g - 18.214 * b + .5, 0, 255).astype(np.uint8)
    return luma.tobytes() + np.stack([u, v], -1).tobytes()


def pictures(clip, size):
    """`clip`'s pictures at `size`, as BGRA for the encoder here and NV12 for
    NVENC and the metrics, made once."""
    bgra, planes = args.work / f'{clip}-{size}.bgra', args.work / f'{clip}-{size}.nv12'
    width, height = map(int, size.split('x'))
    if planes.exists() and planes.stat().st_size == width * height * 3 // 2 * args.frames:
        return bgra, planes
    with bgra.open('wb') as colour, planes.with_suffix('.part').open('wb') as yuv:
        for rgb in CLIPS[clip](width, height, args.frames):
            alpha = np.full((height, width, 1), 255, np.uint8)
            colour.write(np.concatenate([rgb[..., ::-1], alpha], -1).tobytes())
            yuv.write(nv12(rgb))
    planes.with_suffix('.part').rename(planes)
    return bgra, planes


def encode(job, folder, pace):
    """One encode: the stream's file, and each picture's bytes, keyframe flag,
    and microseconds: for Vulkan the convert and the encode, then the encode
    alone; for NVENC the encode, its pictures already on the GPU."""
    clip, size, kbps, codec, config = job
    bgra, planes = pictures(clip, size)
    stream = folder / 'stream'
    key = args.frames // 2
    kind, _, settings = config.partition(':')
    if kind == 'vk':
        times = folder / 'times.csv'
        subprocess.run([args.encoder, args.node, codec, size, str(args.fps), str(kbps), bgra, stream, times,
                        f'key={key}', *filter(None, settings.split(',')), *(['pace'] if pace else [])],
                       check=True, capture_output=True,
                       env=os.environ | ({'LD_LIBRARY_PATH': args.libraries} if args.libraries else {}))
        frames = [tuple(map(int, line.split(',')))[1:] for line in times.read_text().split()]
        return stream, [(size, key, took, encoded) for key, size, took, encoded in frames]
    name = {'h264': 'h264_nvenc', 'h265': 'hevc_nvenc', 'av1': 'av1_nvenc'}[codec]
    muxer = {'h264': 'h264', 'h265': 'hevc', 'av1': 'obu'}[codec]
    command = [args.ffmpeg, '-hide_banner', '-nostats', '-benchmark_all', '-init_hw_device', 'cuda=cu',
               '-filter_hw_device', 'cu', *(['-re'] if pace else []), '-f', 'rawvideo', '-pix_fmt', 'nv12',
               '-s', size, '-r', str(args.fps), '-i', planes, '-vf', 'hwupload_cuda', '-c:v', name,
               '-preset', 'p4', '-tune', settings, '-rc', 'vbr', '-b:v', f'{kbps}k', '-maxrate', f'{kbps}k',
               '-bufsize', f'{kbps // 2}k', '-zerolatency', '1', '-bf', '0', '-delay', '0', '-forced-idr', '1',
               '-g', '360', '-force_key_frames', f'expr:eq(n,{key})']
    if codec != 'av1':
        command += ['-profile:v', 'main']
    log = subprocess.run([*command, '-y', '-f', muxer, stream], check=True, capture_output=True, text=True).stderr
    # Two lines a picture: sending it, then taking its unit back.
    steps = [int(found) for found in re.findall(r'(\d+) real +encode_video', log)]
    took = [sum(steps[i:i + 2]) for i in range(0, 2 * args.frames, 2)]
    probed = subprocess.run([args.ffmpeg.with_name('ffprobe'), '-v', 'error', '-f', muxer, '-show_entries', 'packet=size,flags',
                             '-of', 'csv=p=0', stream], check=True, capture_output=True, text=True).stdout
    packets = [line.split(',') for line in probed.split()]
    assert len(packets) == args.frames, (job, len(packets))
    keys = {0, key}
    return stream, [(int(p[0]), int(i in keys), took[i], took[i]) for i, p in enumerate(packets)]


def sizes_of(frames, kbps):
    sizes = [size for size, *_ in frames]
    total = sum(sizes)
    average = total / len(sizes)
    window = args.fps // 2
    return {
        'kbps_spent': round(total * 8 * args.fps / len(sizes) / 1000),
        'largest_over_average': round(max(sizes) / average, 2),
        'largest_between_over_cap': round(max(size for size, key, *_ in frames if not key) / (kbps * 125 / args.fps), 2),
        'keyframe_bytes': [size for size, key, *_ in frames if key],
        'peak_half_second_over_cap': round(max(sum(sizes[i:i + window]) for i in range(len(sizes) - window))
                                           * 8 / (window / args.fps) / (kbps * 1000), 2),
    }


def quality(job):
    clip, size, kbps, codec, config = job
    with tempfile.TemporaryDirectory(dir=args.work) as folder:
        folder = Path(folder)
        stream, frames = encode(job, folder, False)
        muxer = {'h264': 'h264', 'h265': 'hevc', 'av1': 'obu'}[codec]
        log = folder / 'vmaf.json'
        graph = ('[0:v]settb=1/60,setpts=N,format=yuv420p[d];[1:v]settb=1/60,setpts=N,format=yuv420p[r];[d][r]libvmaf='
                 f"feature='name=psnr|name=float_ssim':n_subsample={args.subsample}:n_threads=6:log_fmt=json:log_path={log}")
        subprocess.run([args.ffmpeg, '-v', 'error', '-f', muxer, '-i', stream, '-f', 'rawvideo',
                        '-pix_fmt', 'nv12', '-s', size, '-i', pictures(clip, size)[1], '-lavfi', graph,
                        '-f', 'null', '-'], check=True, capture_output=True)
        scored = json.loads(log.read_text())
        expected = math.ceil(args.frames / args.subsample)
        assert len(scored['frames']) == expected, (job, len(scored['frames']))
        pooled = scored['pooled_metrics']
        low = sorted(frame['metrics']['vmaf'] for frame in scored['frames'])[expected // 100]
        return {'vmaf': round(pooled['vmaf']['mean'], 2), 'vmaf_1pct': round(low, 2),
                'psnr_y': round(pooled['psnr_y']['mean'], 2), 'ssim': round(pooled['float_ssim']['mean'], 5),
                **sizes_of(frames, kbps)}


def encoder_load(stop, seen):
    watcher = subprocess.Popen(['nvidia-smi', 'dmon', '-s', 'u', '-d', '1'], stdout=subprocess.PIPE, text=True)
    for line in watcher.stdout:
        fields = line.split()
        if fields and fields[0].isdigit():
            seen.append(int(fields[3]))
        if stop.is_set():
            break
    watcher.kill()


def timed(job):
    """One paced run of `job`."""
    with tempfile.TemporaryDirectory(dir=args.work) as folder:
        stop, seen = threading.Event(), []
        watcher = threading.Thread(target=encoder_load, args=(stop, seen))
        load = os.getloadavg()[0]
        watcher.start()
        _, frames = encode(job, Path(folder), True)
        stop.set()
        watcher.join()
    # The first pictures set the session up.
    run = {'encoder_percent': max(seen, default=0), 'load': load}
    for name, column in (('', 3), ('all_', 2)):
        took = sorted(frame[column] for frame in frames[10:])
        run[f'{name}median_ms'] = statistics.median(took) / 1000
        run[f'{name}p99_ms'] = took[len(took) * 99 // 100] / 1000
    return run


def summed(runs):
    """The median of each run's figures, and how far the runs spread."""
    result = {}
    for name in ('median_ms', 'p99_ms', 'all_median_ms', 'all_p99_ms'):
        values = [run[name] for run in runs]
        result[name] = round(statistics.median(values), 3)
        result[f'{name}_spread'] = [round(min(values), 3), round(max(values), 3)]
    result['encoder_percent'] = max(run['encoder_percent'] for run in runs)
    result['load'] = round(max(run['load'] for run in runs), 1)
    return result


jobs = [(clip, size, int(kbps), codec, config)
        for clip in args.clips.split(',') for size in args.sizes.split(',') for kbps in args.rates.split(',')
        for codec in args.codecs.split(',') for config in args.configs]
# What the output already has isn't run again.
if args.output.exists():
    done = {(r['clip'], r['size'], r['kbps'], r['codec'], r['config'])
            for r in map(json.loads, args.output.read_text().splitlines())}
    jobs = [job for job in jobs if job not in done]
for clip, size in sorted({(job[0], job[1]) for job in jobs}):
    pictures(clip, size)


def report(job, result):
    line = dict(zip(('clip', 'size', 'kbps', 'codec', 'config'), job)) | result
    with args.output.open('a') as out:
        out.write(json.dumps(line) + '\n')
    print(json.dumps(line), flush=True)


if args.timing:
    # Each config once a round, so what else the machine does falls on all.
    runs = {job: [] for job in jobs}
    for _ in range(args.repeat):
        for job in jobs:
            runs[job].append(timed(job))
    for job in jobs:
        report(job, summed(runs[job]))
else:
    # Scoring takes every processor it can; let other work go first.
    os.nice(10)
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        for job, result in zip(jobs, pool.map(quality, jobs)):
            report(job, result)
