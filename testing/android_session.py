#!/usr/bin/env python3
"""The Android smoke run of scripts/test-android: install the test APK on a
headless emulator, sign in to testing/fake_discord.ts with its token, open a
server, send a message, press Back and reopen the app, with a screenshot of each
step.
"""
import argparse
import json
import signal
import sys
import time
import urllib.request
from pathlib import Path

from android_device import (ACTIVITY, INSPECT, KEY_BACK, KEY_ENTER, ROOT, SCALE, WIDTH, Device, Failure,
                            until)

# The fake's test token, and #general of its server called "Server".
TOKEN = 'icebreak-test-token'
GENERAL = '1400000000000000102'


def server_tile(element):
    return (element.get('key') or '').startswith('rail/discord:') and element.get('label') == 'Server'


def channel_row(name):
    return lambda element: element.get('key') == 'row' and element.get('label') == name


def keyboard(device, up=True):
    until(f'the keyboard {"coming up" if up else "going away"}',
          lambda: device.keyboard_shown() == up, 30, 1)


def sign_in(device):
    device.wait('the sign-in screen', 'signin/card', 180)
    device.shot('sign-in', settle=3)
    device.tap(device.wait('the choice of Discord', 'signin/network/discord'))
    device.wait('Discord\'s sign-in', 'signin/token')
    device.tap(device.scroll_to('the token field', 'signin/token'))
    keyboard(device)
    device.shot('token-focused', settle=2)
    device.type_text(TOKEN)
    device.shot('token-typed', settle=3)
    # Android's Back puts the keyboard away, which uncovers the button.
    device.key(KEY_BACK)
    keyboard(device, up=False)
    device.tap(device.wait('the button that links the token', 'signin/link'))
    device.wait('the servers after signing in', 'rail/list', 90)
    device.shot('home', settle=3)


def open_server(device):
    device.tap(device.wait('the server called Server', server_tile))
    device.wait('its #general', channel_row('general'))
    device.shot('server', settle=3)
    # Found again: the server's events and voice states arrive after its channels.
    device.tap(device.wait('its #general', channel_row('general')))
    device.wait('the conversation', 'composer')
    device.shot('channel', settle=3)


def fake_holds(device, words):
    """Whether the fake has `words` as a message of #general."""
    request = urllib.request.Request(f'{device.fake_url}/api/v9/channels/{GENERAL}/messages?limit=10',
                                     headers={'Authorization': TOKEN})
    with urllib.request.urlopen(request, timeout=10) as answer:
        return any(message['content'] == words for message in json.load(answer))


def focus_composer(device):
    """Taps the composer until its keyboard is up and stays up: on a slow
    machine the app has been seen to close it again just after it opened."""
    def stays():
        device.tap(device.wait('the composer', 'composer'))
        keyboard(device)
        time.sleep(3)
        return device.keyboard_shown()

    until('the keyboard staying up over the composer', stays, 60)


def send_message(device):
    # Each run's fake starts without it.
    words = 'hello from the phone'
    focus_composer(device)
    device.tap_keys(words)
    until('the words in the composer',
          lambda: (device.find('composer') or {}).get('text') == words, 30, 1)
    device.shot('message-typed', settle=3)
    # The on-screen keyboard's Enter does nothing yet and the composer has no
    # send button, so this doesn't show a phone can send. A hardware keyboard's
    # Enter does, once the on-screen keyboard is away.
    device.key(KEY_BACK)
    keyboard(device, up=False)
    device.key(KEY_ENTER)
    until('the message reaching the fake', lambda: fake_holds(device, words), 30, 1)
    device.wait('the message in the conversation',
                lambda element: element.get('text') == words and element.get('key') != 'composer')
    device.shot('message-sent', settle=2)
    # Back is pressed as someone who has just typed would: with the keyboard up.
    focus_composer(device)


def press_back(device):
    """Presses Back until the conversation closes, and says how often it took."""
    for presses in range(1, 7):
        device.key(KEY_BACK)
        time.sleep(3)
        if device.find('rail/list') and not device.find('composer'):
            device.shot('back')
            return presses
    raise Failure('six presses of Back did not leave the conversation')


def reopen(device):
    """Makes the app a new activity in the same process, as after Back on
    Android 11 and older, or when Android reclaims only the screen."""
    pid = device.app_pid()
    # FLAG_ACTIVITY_NEW_TASK | FLAG_ACTIVITY_CLEAR_TASK: the old one is destroyed.
    device.shell('am', 'start', '-W', '-f', '0x10008000', '-n', ACTIVITY,
                 # The new activity reads its own intent for the inspect socket.
                 '--es', 'dev.rune.INSPECT_SOCKET', f'localabstract:{INSPECT}')
    time.sleep(5)
    device.wait('the servers after reopening', 'rail/list', 90)
    if device.app_pid() != pid:
        raise Failure('reopening the app started a new process')
    device.shot('reopened', settle=3)


def zoom(device):
    """The window's zoom, from how many points across its root lays out."""
    return (WIDTH / SCALE) / device.elements()[0]['rect'][2]


def walk(device, report):
    sign_in(device)
    report['zoom'] = round(zoom(device), 3)
    if abs(report['zoom'] - 1) > .01:
        raise Failure(f'the window is zoomed to {report["zoom"]:.0%}, not 100%')
    open_server(device)
    send_message(device)
    report['back_presses'] = press_back(device)
    reopen(device)


def crashes(device):
    log = (device.out / 'logcat.txt').read_text(errors='replace')
    return [line for line in log.splitlines()
            if 'panicked at' in line or 'FATAL EXCEPTION' in line or 'Fatal signal' in line]


def run(apk, out):
    report = {'apk': str(apk), 'apk_bytes': apk.stat().st_size}
    started = time.monotonic()
    with Device(out) as device:
        report['booted_after_s'] = round(time.monotonic() - started)
        device.start_fake()
        device.install(apk)
        device.start_app()
        try:
            walk(device, report)
            if crashes(device):
                raise Failure('the log holds a crash:\n' + '\n'.join(crashes(device)[:10]))
        except Failure:
            (out / 'failure-tree.json').write_text(json.dumps(device.elements(), indent=1))
            device.shot('failure', settle=0)
            raise
        report['screenshots'] = [str(path) for path in device.shots]
    report['emulator_peak_mib'] = device.peak_mib
    report['took_s'] = round(time.monotonic() - started)
    (out / 'report.json').write_text(json.dumps(report, indent=1) + '\n')
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apk', type=Path, required=True, help='a scripts/build-android --test x86_64 APK')
    parser.add_argument('--out', type=Path, default=ROOT / 'target/android-test')
    args = parser.parse_args()
    # So that a cancelled run still stops the emulator.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    try:
        report = run(args.apk.resolve(), args.out.resolve())
    except Failure as failure:
        raise SystemExit(f'test-android: {failure}')
    print(json.dumps(report, indent=1))


if __name__ == '__main__':
    main()
