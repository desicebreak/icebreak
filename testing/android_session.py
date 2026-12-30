#!/usr/bin/env python3
"""The Android smoke run of scripts/test-android: install the test APK on a
headless emulator, sign in to testing/fake_discord.ts with its token, open a
server, send messages from the on-screen keyboard and from a hardware one,
press Back, change the theme, reopen the app, play a video, run a plugin
(android_plugins.py) and hold a call with the phone locked (android_call.py),
with a screenshot of each step.
"""
import argparse
import json
import signal
import sys
import time
import urllib.request
from pathlib import Path

import android_plugins
import android_share
from android_background import walk_background
from android_call import walk_call
from android_device import (ACTIVITY, INSPECT, KEY_A, KEY_BACK, KEY_CTRL, KEY_ENTER, KEY_SHIFT, RETURN_KEY, ROOT, SCALE, WIDTH, Device, Failure, until)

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


def refused(element):
    return "accept that token" in (element.get('label') or element.get('text') or '')


def sign_in(device):
    device.wait('the sign-in screen', 'signin/card', 180)
    device.shot('sign-in', settle=3)
    device.tap(device.wait('the choice of Discord', 'signin/network/discord'))
    device.wait('Discord\'s sign-in', 'signin/token')
    # Low on the screen, where the keyboard will come up over it.
    device.tap(device.scroll_to('the token field', 'signin/token', above=.95))
    keyboard(device)
    device.shot('token-focused', settle=2)
    above_keyboard(device, 'the token field', 'signin/token')
    # A slow emulator drops a character now and then: the token is typed again
    # where the server refused it.
    for attempt in range(3):
        if attempt:
            print('test-android: the token was refused; typing it again', flush=True)
            keyboard(device)
            device.chord(KEY_CTRL, KEY_A)
        device.type_text(TOKEN)
        device.shot('token-typed', settle=3)
        # The on-screen keyboard's Go signs in.
        device.shell('input', 'tap', *map(str, RETURN_KEY))
        # The refusal before stays on screen until the new try begins.
        time.sleep(5)
        if until('the servers after signing in, or a refusal',
                 lambda: 'in' if device.find('rail/list') else device.find(refused) and 'refused', 90, 1) == 'in':
            break
    else:
        raise Failure('the token was refused three times')
    device.shot('home', settle=3)


def open_server(device):
    device.tap(device.wait('the server called Server', server_tile))
    device.wait('its #general', channel_row('general'))
    device.shot('server', settle=3)
    # Found again: the server's events and voice states arrive after its channels.
    device.tap(device.wait('its #general', channel_row('general')))
    device.wait('the conversation', 'composer')
    device.shot('channel', settle=3)


def video(element, part):
    return (element.get('key') or '').startswith(f'{part}/')


def play_video(device):
    """The clip Bob posts: its poster in the column, then playing with its
    time going on, then full screen and back. The screenshots don't show the
    picture: the emulator's Vulkan can't import a decoder's buffers."""
    request = urllib.request.Request(f'{device.fake_url}/_control/clip', method='POST')
    urllib.request.urlopen(request, timeout=10).close()
    play = device.wait('the play button of a video', lambda element: video(element, 'video/play'))
    device.shot('video-posters', settle=3)
    device.tap(play)
    device.wait('the video playing', lambda element: video(element, 'video/picture'))
    until('its time passing 0:02 of 0:06', lambda: device.find(
        lambda element: element.get('text') in ('0:02 / 0:06', '0:03 / 0:06', '0:04 / 0:06')), 60, .5)
    device.shot('video-playing', settle=0)
    device.tap(device.wait('the full screen button', lambda element: video(element, 'media/fullscreen')))
    device.wait('the video in full screen', 'media/fullscreen-overlay')
    device.shot('video-full-screen', settle=2)
    device.tap(device.wait('the way out of full screen', 'media/fullscreen-close'))
    device.gone('full screen closing', 'media/fullscreen-overlay')


def above_keyboard(device, what, key):
    def above():
        top, bottom = device.keyboard_top(), device.bottom(device.wait(what, key))
        return top is not None and bottom <= top

    try:
        until(f'{what} above the keyboard', above, 30, 1)
    except Failure as failure:
        raise Failure(f'{failure}: it ends at {device.bottom(device.wait(what, key)):.0f}, '
                      f'the keyboard starts at {device.keyboard_top()}') from None


def fake_holds(device, words):
    """Whether the fake has `words` as a message of #general."""
    request = urllib.request.Request(f'{device.fake_url}/api/v9/channels/{GENERAL}/messages?limit=10',
                                     headers={'Authorization': TOKEN})
    with urllib.request.urlopen(request, timeout=10) as answer:
        return any(message['content'] == words for message in json.load(answer))


def focus_composer(device):
    """Taps the composer until its keyboard is up and stays up: on a slow
    machine the app has been seen to close it again just after it opened."""
    taps = 0

    def stays():
        nonlocal taps
        taps += 1
        device.tap(device.wait('the composer', 'composer'))
        keyboard(device)
        time.sleep(3)
        return device.keyboard_shown()

    until('the keyboard staying up over the composer', stays, 60)
    return taps


def composed(device, words):
    until(f'{words!r} in the composer',
          lambda: (device.find('composer') or {}).get('text') == words, 30, 1)


def sent(device, words):
    until(f'{words!r} reaching the fake', lambda: fake_holds(device, words), 30, 1)


def send_on_screen(device, report):
    """Two lines from the on-screen keyboard, sent with the button."""
    # Each run's fake starts without them.
    words = 'Hello from the phone\nSecond line'
    report['composer_taps'] = focus_composer(device)
    above_keyboard(device, 'the composer', 'composer')
    device.tap_keys('hello from the phone\nsecond line')
    composed(device, words)
    device.shot('message-typed', settle=3)
    device.tap(device.wait('the send button', 'composer/send'))
    sent(device, words)
    device.wait('the message in the conversation',
                lambda element: element.get('text') == words and element.get('key') != 'composer')
    device.shot('message-sent', settle=2)
    keyboard(device)


def send_from_hardware(device):
    """A hardware keyboard's Shift+Enter and Enter, with the on-screen keyboard
    still up, and its keys landing in the order they were pressed."""
    first, second = 'typed by hardware keys 0123456789', 'and a second line'
    device.type_text(first)
    composed(device, first)
    device.chord(KEY_SHIFT, KEY_ENTER)
    device.type_text(second)
    composed(device, f'{first}\n{second}')
    device.key(KEY_ENTER)
    sent(device, f'{first}\n{second}')


def press_back(device):
    """Presses Back as someone who has just typed would, until the conversation
    closes: once for the keyboard, once for the channel."""
    focus_composer(device)
    for presses in range(1, 7):
        device.key(KEY_BACK)
        time.sleep(3)
        if device.find('rail/list') and not device.find('composer'):
            device.shot('back')
            if presses != 2:
                raise Failure(f'leaving the channel took {presses} presses of Back, not 2')
            return presses
    raise Failure('six presses of Back did not leave the conversation')


def light_theme(device):
    """Chooses the light theme, under which the system bars' icons must turn dark."""
    device.tap(device.wait('the way into Settings', 'account/settings'))
    # Below what the list of sections shows at first.
    device.tap(device.scroll_to('the Appearance section', 'settings/nav/appearance', above=.8))
    device.shot('settings-dark', settle=3)

    if device.dark_bar_icons():
        raise Failure('the bars have dark icons under the dark theme')
    device.tap(device.scroll_to('a light theme', 'settings/theme/catppuccin-latte', above=.9))
    until("dark icons in the light theme's bars", device.dark_bar_icons, 30, 1)
    device.shot('settings-light', settle=5)
    # Back to the list of sections, then out of Settings, which lies over the
    # servers and leaves them in the tree.
    device.key(KEY_BACK)
    device.wait('the list of sections', 'settings/nav/appearance')
    device.key(KEY_BACK)
    device.gone('Settings closing', 'settings/nav/appearance')
    device.shot('home-light', settle=3)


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
    android_share.before_sign_in(device)
    sign_in(device)
    android_share.choose_after_sign_in(device)
    report['zoom'] = round(zoom(device), 3)
    if abs(report['zoom'] - 1) > .01:
        raise Failure(f'the window is zoomed to {report["zoom"]:.0%}, not 100%')
    open_server(device)
    send_on_screen(device, report)
    send_from_hardware(device)
    report['back_presses'] = press_back(device)
    light_theme(device)
    reopen(device)
    # After the steps that need the newest message in view: leaving full screen
    # leaves the conversation scrolled up.
    open_server(device)
    play_video(device)
    android_share.walk(device)
    # Last: the call ends with the app swiped away.
    device.tap(device.wait('the way back', 'mobile/back'))
    android_plugins.walk(device, sys.modules[__name__], report)
    device.tap(device.wait('the server called Server', server_tile))
    walk_call(device, report)
    # From the app swiped away, which the call's walk ends with.
    walk_background(device, report)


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
            # Android's thread dumps, where "the app isn't responding" says
            # why. They're root's.
            device.adb('root', check=False)
            device.adb('wait-for-device', check=False)
            device.adb('pull', '/data/anr', str(out / 'anr'), check=False)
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
