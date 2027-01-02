"""The background connection of scripts/test-android: with the app swiped away,
at Home, locked and dozing, or its process gone, a message still notifies and a
tap on the notification opens its conversation; its Reply sends an answer and
its Mark as Read reads it, without opening the app. The switch in Settings ends the
service and its permanent notification.

Run by itself it does only these steps, from a signed-in start:

    python3 testing/android_background.py --apk dist/android/....apk
"""
import argparse
import json
import re
import signal
import sys
import time
import urllib.request
from pathlib import Path

from android_device import (INSPECT, KEY_BACK, KEY_HOME, KEY_SLEEP, KEY_WAKEUP, PACKAGE, ROOT, Device,
                            Failure, until)

# The fake's #general, and its DM with Dave.
GENERAL = '1400000000000000102'
DM_DAVE = '1400000000000000122'
# MessageService's permanent notification, and the type it runs as: specialUse.
PERMANENT = 7103
SPECIAL_USE = 0x40000000
TOKEN = 'icebreak-test-token'


def notifications(device):
    """The app's notifications that are up, as the system records them."""
    listed = device.shell('dumpsys', 'notification', '--noredact')
    records = re.split(r'(?=NotificationRecord\()', listed)[1:]
    return [record for record in records if f' pkg={PACKAGE} ' in record.partition('\n')[0]]


def saying(device, words):
    return next((record for record in notifications(device) if words in record), None)


def kept(device):
    """Whether the service runs in the foreground with its notification up."""
    kind = re.search(r'isForeground=true [^\n]*types=0x([0-9a-f]+)', device.service('MessageService'))
    return bool(kind and int(kind[1], 16) == SPECIAL_USE
                and any(re.search(rf' id={PERMANENT}\b', record.partition('\n')[0])
                        for record in notifications(device)))


def reads(device, channel):
    """How often the fake was told that `channel` was read."""
    return sum(channel in channels for channels in device.fake_get('/_control/acks'))


def arrives(device, control, words, channel):
    """Has the fake send a message and waits for its notification; nothing
    out of sight may mark its channel read."""
    before = reads(device, channel)
    device.fake_post(control)
    until(f'a notification saying "{words}"', lambda: saying(device, words), 30, 1)
    time.sleep(3)
    if reads(device, channel) != before:
        raise Failure(f'{channel} was marked as read while Icebreak was out of sight')


def in_front(device):
    return PACKAGE in device.shell('dumpsys activity activities | grep -m1 ResumedActivity', check=False)


def tap_it(device, words, name):
    """A tap on the notification brings the app up in the message's conversation."""
    def listed():
        # Android ignores this while the shade is still closing.
        device.shell('cmd', 'statusbar', 'expand-notifications')
        time.sleep(2)
        return device.system_find(words, part=True)

    at = until(f'"{words}" in the shade', listed, 40, 1)
    device.shot(f'{name}-notification', settle=0)
    # Tapped again where a stalled emulator lost the tap.
    for left in reversed(range(3)):
        device.shell('input', 'tap', *map(str, at), check=False)
        try:
            # A cold start's activity is in front before its process exists.
            until('Icebreak in front', lambda: in_front(device) and device.app_pid(), 30, 1)
            break
        except Failure:
            if not left:
                raise
            at = until(f'"{words}" in the shade', listed, 40, 1)
    # Its conversation, which the message itself shows. The window reports
    # none as read, so the fake hears nothing of it.
    device.wait('the message in its conversation',
                lambda element: words in (element.get('text') or ''), 90)
    until('the tapped notification gone', lambda: not saying(device, words), 20, 1)
    device.shot(f'{name}-opened', settle=3)


def swiped_away(device, report):
    """The app is gone from the recent apps; its process and connection aren't."""
    # Android keeps an app resumed while the recent apps show it: a message sent
    # before the swipe has taken it away is rightly not notified.
    # A `Hist` line is an activity still in a task.
    until('the swiped activity gone',
          lambda: not re.search(r'Hist +#\d+: ActivityRecord\{[^\n]*IcebreakActivity',
                                device.shell('dumpsys', 'activity', 'activities')), 30, 1)
    pid = until('the app\'s process kept after the swipe', device.app_pid, 20, 1)
    until('the background service and its notification', lambda: kept(device), 30, 1)
    words = "it's Dave"
    arrives(device, '/_control/dm', words, DM_DAVE)
    tap_it(device, words, 'swiped-away')
    if device.app_pid() != pid:
        raise Failure('opening from a notification after a swipe started a new process')
    report['kept_when_swiped_away'] = True


def at_home(device):
    device.key(KEY_HOME)
    device.shot('home-connected', settle=3)
    words = 'are you in for co-op'
    arrives(device, '/_control/mention', words, GENERAL)
    tap_it(device, words, 'at-home')


def blocked(device):
    """What the network policy says of the app's traffic."""
    uid = re.search(r'(?:appId|userId)=(\d+)', device.shell('dumpsys', 'package', PACKAGE))[1]
    policy = device.shell('dumpsys', 'netpolicy')
    return [line.strip() for line in policy.splitlines() if re.search(rf'\b{uid}\b', line)]


def locked_and_dozing(device, report):
    device.key(KEY_HOME)
    time.sleep(2)
    device.key(KEY_SLEEP)
    until('the screen off', lambda: 'mWakefulness=Awake' not in device.shell('dumpsys', 'power'), 20, 1)
    words = "it's Dave"
    try:
        device.shell('dumpsys', 'battery', 'unplug')
        # An emulator has Doze switched off, where force-idle changes nothing.
        device.shell('dumpsys', 'deviceidle', 'enable', 'all')
        device.shell('dumpsys', 'deviceidle', 'force-idle', 'deep')
        report['doze_state'] = device.shell('dumpsys', 'deviceidle', 'get', 'deep').strip()
        if report['doze_state'] != 'IDLE':
            raise Failure(f'the device did not doze: {report["doze_state"]}')
        time.sleep(30)
        report['network_policy_in_doze'] = blocked(device)
        if not kept(device):
            raise Failure('the background service did not last into Doze')
        arrives(device, '/_control/dm', words, DM_DAVE)
    finally:
        device.shell('dumpsys', 'deviceidle', 'unforce', check=False)
        device.shell('dumpsys', 'battery', 'reset', check=False)
    device.key(KEY_WAKEUP)
    device.shot('lock-screen', settle=3)
    device.shell('wm', 'dismiss-keyguard')
    time.sleep(1)
    tap_it(device, words, 'locked')


def turn_switch(device, on):
    """From a conversation, to Settings → Notifications, and its switch turned."""
    def settings_in_reach():
        found = device.find('account/settings')
        if not found:
            device.key(KEY_BACK)
        return found

    def turned():
        if on:
            return kept(device)
        return not device.service('MessageService') and not saying(device, 'Icebreak is connected')

    until('the way into Settings', settings_in_reach, 30, 3)
    device.tap_until(lambda: device.wait('the way into Settings', 'account/settings'),
                     'Settings', lambda: device.find('settings/nav/appearance'))
    device.tap_until(lambda: device.scroll_to('the Notifications section', 'settings/nav/notifications',
                                              above=.8),
                     'the Notifications section', lambda: device.find('settings/background-connection'))
    # A second tap would turn it back: only while it hasn't turned.
    for _ in range(3):
        device.tap(device.scroll_to('the switch', 'settings/background-connection', above=.9))
        try:
            until('the switch taken', turned, 30, 2)
            break
        except Failure:
            continue
    until(f'the service and its notification {"back" if on else "gone"}', turned, 30, 2)
    device.shot(f'switched-{"on" if on else "off"}', settle=3)
    for _ in range(4):
        if not (device.find('settings/background-connection') or device.find('settings/nav/appearance')):
            return
        device.key(KEY_BACK)
        time.sleep(3)
    raise Failure('Back did not leave Settings')


def press_button(device, words, button):
    """Presses `button` on the notification holding `words`, opened up in the
    shade where it's folded."""
    def pressable():
        device.shell('cmd', 'statusbar', 'expand-notifications')
        time.sleep(2)
        at = device.system_find(button)
        folded = not at and device.system_find(words, part=True)
        if folded:
            x, y = folded
            device.shell('input', 'swipe', *map(str, (x, y, x, y + 500, 400)))
            time.sleep(1)
        return at

    at = until(f'"{button}" on the notification', pressable, 60, 1)
    device.shell('input', 'tap', *map(str, at))


def latest(device, channel):
    """The fake's newest message of `channel`."""
    asked = urllib.request.Request(f'{device.fake_url}/api/v9/channels/{channel}/messages?limit=1',
                                   headers={'Authorization': TOKEN})
    with urllib.request.urlopen(asked, timeout=10) as answer:
        return json.load(answer)[0]


def answered(device, report):
    """A reply in the notification is sent without opening the app, and Mark
    as Read reads the conversation; the notification goes either way."""
    device.key(KEY_HOME)
    time.sleep(2)
    words = "it's Dave"
    arrives(device, '/_control/dm', words, DM_DAVE)
    press_button(device, words, 'Reply')
    time.sleep(2)
    device.type_text('back in five')
    time.sleep(1)
    device.shot('answering', settle=0)
    device.system_tap('Send beside the answer', 'Send', 'Send message')
    until('the answer sent', lambda: latest(device, DM_DAVE)['content'] == 'back in five', 30, 1)
    until('the answered notification gone', lambda: not saying(device, words), 30, 1)
    if in_front(device):
        raise Failure('answering opened the app')
    device.shell('cmd', 'statusbar', 'collapse')

    before = reads(device, DM_DAVE)
    arrives(device, '/_control/dm', words, DM_DAVE)
    press_button(device, words, 'Mark as Read')
    until('the conversation read', lambda: reads(device, DM_DAVE) > before, 30, 1)
    until('the read notification gone', lambda: not saying(device, words), 30, 1)
    device.shell('cmd', 'statusbar', 'collapse')
    report['answered_and_read_from_notifications'] = True


def process_gone(device, report):
    """With the connection off nothing keeps the process; the notification it
    left opens its conversation in a new one."""
    turn_switch(device, on=False)
    pid = device.app_pid()
    device.key(KEY_HOME)
    time.sleep(1)
    words = "it's Dave"
    arrives(device, '/_control/dm', words, DM_DAVE)
    device.shell('am', 'kill', PACKAGE)
    until('the process gone', lambda: not device.app_pid(), 30, 1)
    if not saying(device, words):
        raise Failure('the notification went with the process')
    tap_it(device, words, 'cold-start')
    if device.app_pid() == pid:
        raise Failure('the process was never stopped')
    report['opened_from_a_cold_start'] = True
    turn_switch(device, on=True)


def walk_background(device, report):
    """From the app swiped away, signed in, with the connection kept."""
    swiped_away(device, report)
    at_home(device)
    answered(device, report)
    locked_and_dozing(device, report)
    process_gone(device, report)


def alone(apk, out):
    """walk_background without the walks before it."""
    from android_session import crashes, open_server

    report = {'apk': str(apk)}
    with Device(out) as device:
        device.start_fake()
        device.install(apk)
        device.start_app()
        try:
            # Again, signed in: what a process that a notification starts keeps.
            device.shell('am', 'force-stop', PACKAGE)
            device.launch(ICEBREAK_DISCORD_TEST_SERVER=device.fake_url,
                          RUNE_INSPECT_SOCKET=f'localabstract:{INSPECT}',
                          **{'dev.rune.INSPECT_SOCKET': f'localabstract:{INSPECT}'})
            device.wait('the servers', 'rail/list', 180)
            open_server(device)
            device.swipe_from_recents()
            walk_background(device, report)
            if crashes(device):
                raise Failure('the log holds a crash:\n' + '\n'.join(crashes(device)[:10]))
        except Failure:
            (out / 'failure-tree.json').write_text(json.dumps(device.elements(), indent=1))
            device.shot('failure', settle=0)
            raise
    (out / 'report.json').write_text(json.dumps(report, indent=1) + '\n')
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apk', type=Path, required=True, help='a scripts/build-android --test x86_64 APK')
    parser.add_argument('--out', type=Path, default=ROOT / 'target/android-background')
    args = parser.parse_args()
    # So that a cancelled run still stops the emulator.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    try:
        report = alone(args.apk.resolve(), args.out.resolve())
    except Failure as failure:
        raise SystemExit(f'test-android: {failure}')
    print(json.dumps(report, indent=1))


if __name__ == '__main__':
    main()
