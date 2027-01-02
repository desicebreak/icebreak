#!/usr/bin/env python3
"""Drives `scripts/build-android --beside`'s app on a real Android phone,
against testing/fake_discord.ts, for looking at it and measuring it.

  testing/phone.py start [--apk APK] [-- FAKE ARGS]  installs, signs in and waits
  testing/phone.py do STEP...    'tap KEY' 'swipe X Y X Y MS' 'shot NAME' 'keys'
                                 'back' 'type WORDS' 'sleep S' 'rect KEY'
  testing/phone.py frames STEP...  the steps, and how evenly frames showed meanwhile
  testing/phone.py cold [TIMES]    how long a cold start takes to its first frame
  testing/phone.py stop [--remove]  ends the fake and the app, and uninstalls it

The phone is its owner's: this starts, reads and stops that one app, which
shares nothing with Icebreak, and takes a screenshot only while it's in front.
Points are Rune's, the window's. Needs Bun (the dev shell) and adb; ADB_SERIAL
picks a phone.
"""
import contextlib
import json
import os
import re
import signal
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

import android_device
from android_device import Device, Failure, free_port, until

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'target/phone'
STATE = OUT / 'state.json'
APP = 'dev.icebreak.sample'
TOKEN = 'icebreak-test-token'


class Phone(Device):
    def __init__(self, state=None):
        super().__init__(OUT)
        OUT.mkdir(parents=True, exist_ok=True)
        android_device.SERIAL = os.environ.get('ADB_SERIAL') or self.only_phone()
        android_device.PACKAGE = APP
        android_device.ACTIVITY = f'{APP}/dev.icebreak.IcebreakActivity'
        said = self.shell('wm', 'density')
        android_device.SCALE = self.scale = int(re.findall(r'\d+', said)[-1]) / 160
        said = re.findall(r'(\d+)x(\d+)', self.shell('wm', 'size'))[-1]
        android_device.WIDTH, android_device.HEIGHT = map(int, said)
        if state:
            self.fake_url, self.inspect_port = state['fake'], state['inspect']

    def only_phone(self):
        listed = subprocess.run(['adb', 'devices'], capture_output=True, text=True).stdout
        phones = [line.split()[0] for line in listed.splitlines()[1:]
                  if line.endswith('device') and not line.startswith('emulator-')]
        if len(phones) != 1:
            raise Failure(f'{len(phones)} phones are connected; name one in ADB_SERIAL')
        return phones[0]

    def in_front(self):
        shown = self.shell('dumpsys', 'activity', 'activities')
        front = re.search(r'topResumedActivity=.*? (\S+)/', shown)
        return bool(front) and front[1].endswith(APP)

    def shot(self, name, settle=0):
        time.sleep(settle)
        if not self.in_front():
            raise Failure('the app is not in front; no screenshot is taken of anything else')
        (OUT / f'{name}.png').write_bytes(self.adb('exec-out', 'screencap', '-p'))
        print(f'shot {name}: {OUT / name}.png')

    def input(self, *words):
        if not self.in_front():
            raise Failure('the app is not in front; nothing else is touched')
        self.shell('input', *map(str, words))

    def pixels(self, *points):
        return [round(float(point) * self.scale) for point in points]

    def begin(self, apk, fake):
        port = free_port()
        self.fake_url = f'http://127.0.0.1:{port}'
        process = subprocess.Popen(
            ['bun', str(ROOT / 'testing/fake_discord.ts'), '--port', str(port), *fake],
            stdout=(OUT / 'fake.log').open('wb'), stderr=subprocess.STDOUT, start_new_session=True)

        def healthy():
            with contextlib.suppress(OSError):
                return urllib.request.urlopen(f'{self.fake_url}/_control/health', timeout=1)
            return None

        until('the fake Discord', healthy, 30)
        self.adb('reverse', f'tcp:{port}', f'tcp:{port}')
        if apk:
            self.adb('install', '-r', str(apk), timeout=600)
        self.shell('pm', 'clear', APP)
        self.shell('pm', 'grant', APP, 'android.permission.POST_NOTIFICATIONS')
        self.launch(**self.extras(unlinked=True))
        self.forward()
        STATE.write_text(json.dumps({'fake': self.fake_url, 'inspect': self.inspect_port,
                                     'pid': process.pid}))
        self.tap(self.wait('the choice of Discord', 'signin/network/discord', 60))
        self.tap(self.wait("Discord's sign-in", 'signin/token'))
        time.sleep(1)
        self.input('text', TOKEN)
        self.input('keyevent', android_device.KEY_ENTER)
        self.wait('Home', 'rail/list', 60)

    def extras(self, unlinked=False):
        socket = f'localabstract:{android_device.INSPECT}'
        extras = {'ICEBREAK_DISCORD_TEST_SERVER': self.fake_url, 'RUNE_INSPECT_SOCKET': socket,
                  'dev.rune.INSPECT_SOCKET': socket}
        return extras | ({'ICEBREAK_DISCORD_TEST_UNLINKED': '1'} if unlinked else {})

    def forward(self):
        answer = self.adb('forward', 'tcp:0', f'localabstract:{android_device.INSPECT}')
        self.inspect_port = int(answer.decode().strip())

    def relink(self):
        time.sleep(.5)

    def named(self, key):
        """An element by its key, by `key*` how it starts, or by `=words` what it says."""
        if key.startswith('='):
            return lambda element: key[1:] in (element.get('label'), element.get('text'))
        if key.endswith('*'):
            return lambda element: (element.get('key') or '').startswith(key[:-1])
        return key

    def step(self, step):
        verb, _, rest = step.partition(' ')
        if verb == 'tap':
            x, y, width, height = self.wait(rest, self.named(rest), 15)['rect']
            self.input('tap', *self.pixels(x + width / 2, y + height / 2))
        elif verb == 'at':
            self.input('tap', *self.pixels(*rest.split()))
        elif verb == 'hold':
            x, y = self.pixels(*rest.split())
            self.input('swipe', x, y, x, y, 700)
        elif verb == 'swipe':
            *points, ms = rest.split()
            self.input('swipe', *self.pixels(*points), ms)
        elif verb == 'type':
            self.input('text', rest.replace(' ', '%s'))
        elif verb == 'back':
            self.input('keyevent', android_device.KEY_BACK)
        elif verb == 'sleep':
            time.sleep(float(rest))
        elif verb == 'shot':
            self.shot(rest)
        elif verb == 'keys':
            for element in self.elements():
                if element.get('key') or element.get('text'):
                    print(element.get('key'), element['rect'], (element.get('text') or '')[:50])
        elif verb == 'rect':
            print(rest, self.wait(rest, self.named(rest), 15)['rect'])
        else:
            raise Failure(f'no step called {verb}')

    def frames(self, steps):
        """What SurfaceFlinger counted of the app's frames while `steps` ran."""
        self.shell('dumpsys', 'SurfaceFlinger', '--timestats', '-clear', '-enable')
        try:
            for step in steps:
                self.step(step)
            told = self.shell('dumpsys', 'SurfaceFlinger', '--timestats', '-dump', '-maxlayers', '40')
        finally:
            self.shell('dumpsys', 'SurfaceFlinger', '--timestats', '-disable', '-clear')
        (OUT / 'timestats.txt').write_text('\n\n'.join(
            part for part in told.split('\n\n') if APP in part))
        for layer in re.split(r'\n(?=layerName = |displayRefreshRate = )', told):
            if APP not in layer:
                continue
            name = re.search(r'layerName = (.*)', layer)
            total = re.search(r'totalFrames = (\d+)', layer)
            spread = re.search(r'present2present histogram is as below:\n(.*)', layer)
            if not (name and total and spread):
                continue
            counts = {int(ms): int(count) for ms, count in re.findall(r'(\d+)ms=(\d+)', spread[1])}
            counts = {ms: count for ms, count in counts.items() if count}
            shown = sum(counts.values())
            if shown < 5:
                continue
            slow = sum(count for ms, count in counts.items() if 12 <= ms < 200)
            print(f'{name[1][:60]}: {total[1]} frames; over 12 ms: {slow} of {shown}; {counts}')

    def cold(self, times):
        for _ in range(times):
            self.shell('am', 'force-stop', APP)
            time.sleep(1.5)
            words = [part for name, value in self.extras().items() for part in ('--es', name, value)]
            said = self.shell('am', 'start', '-W', '-n', android_device.ACTIVITY, *words)
            began = time.monotonic()
            until('a channel list', lambda: self.find('rail/list'), 30, .02)
            after = (time.monotonic() - began) * 1000
            print(re.search(r'TotalTime: (\d+)', said)[1], 'ms to the first frame,',
                  f'{after:.0f} ms more to Home')


def main():
    verb, *words = sys.argv[1:] or ['']
    if verb == 'start':
        cut = words.index('--') if '--' in words else len(words)
        ours, fake = words[:cut], words[cut + 1:]
        apk = ours[ours.index('--apk') + 1] if '--apk' in ours else None
        Phone().begin(apk, fake)
        return
    state = json.loads(STATE.read_text()) if STATE.exists() else None
    if verb not in ('do', 'frames', 'cold', 'stop') or not state:
        sys.exit(__doc__)
    phone = Phone(state)
    if verb == 'do':
        for step in words:
            phone.step(step)
    elif verb == 'frames':
        phone.frames(words)
    elif verb == 'cold':
        phone.cold(int(words[0]) if words else 5)
    else:
        phone.shell('am', 'force-stop', APP)
        if '--remove' in words:
            phone.adb('uninstall', APP, check=False)
        phone.adb('reverse', '--remove', f"tcp:{state['fake'].rpartition(':')[2]}", check=False)
        phone.adb('forward', '--remove', f"tcp:{state['inspect']}", check=False)
        with contextlib.suppress(ProcessLookupError):
            os.killpg(state['pid'], signal.SIGTERM)
        STATE.unlink()


if __name__ == '__main__':
    try:
        main()
    except Failure as failure:
        sys.exit(f'phone: {failure}')
