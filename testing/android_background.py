"""The background connection of scripts/test-android: with the app swiped away,
at Home, locked and dozing, or its process gone, a message still notifies and a
tap on the notification opens its conversation. The switch in Settings ends the
service and its permanent notification.
"""
import re
import time

from android_device import KEY_BACK, KEY_HOME, KEY_SLEEP, KEY_WAKEUP, PACKAGE, Failure, until

# The fake's #general, and its DM with Dave.
GENERAL = '1400000000000000102'
DM_DAVE = '1400000000000000122'
# MessageService's permanent notification, and the type it runs as: specialUse.
PERMANENT = 7103
SPECIAL_USE = 0x40000000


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
    """Has the fake send a message and waits for its notification; returns how
    often the channel had been read, which nothing out of sight may add to."""
    before = reads(device, channel)
    device.fake_post(control)
    until(f'a notification saying "{words}"', lambda: saying(device, words), 30, 1)
    time.sleep(3)
    if reads(device, channel) != before:
        raise Failure(f'{channel} was marked as read while Icebreak was out of sight')
    return before


def tap_it(device, words, channel, before, name):
    """A tap on the notification brings the app up in the message's conversation."""
    device.shell('cmd', 'statusbar', 'expand-notifications')
    device.shot(f'{name}-notification', settle=2)
    at = until(f'"{words}" in the shade', lambda: device.system_find(words, part=True), 40, 1)
    device.shell('input', 'tap', *map(str, at))
    until('Icebreak in front', lambda: PACKAGE in device.shell(
        'dumpsys activity activities | grep -m1 ResumedActivity', check=False), 30, 1)
    device.wait('the conversation', 'composer', 90)
    until(f'the fake seeing {channel} read', lambda: reads(device, channel) > before, 30, 1)
    until('the tapped notification gone', lambda: not saying(device, words), 20, 1)
    device.shot(f'{name}-opened', settle=3)


def swiped_away(device, report):
    """The app is gone from the recent apps; its process and connection aren't."""
    pid = until('the app\'s process kept after the swipe', device.app_pid, 20, 1)
    until('the background service and its notification', lambda: kept(device), 30, 1)
    words = "it's Dave"
    before = arrives(device, '/_control/dm', words, DM_DAVE)
    tap_it(device, words, DM_DAVE, before, 'swiped-away')
    if device.app_pid() != pid:
        raise Failure('opening from a notification after a swipe started a new process')
    report['kept_when_swiped_away'] = True


def at_home(device):
    device.key(KEY_HOME)
    device.shot('home-connected', settle=3)
    words = 'are you in for co-op'
    before = arrives(device, '/_control/mention', words, GENERAL)
    tap_it(device, words, GENERAL, before, 'at-home')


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
        device.shell('dumpsys', 'deviceidle', 'force-idle')
        report['doze_state'] = device.shell('dumpsys', 'deviceidle', 'get', 'deep')
        time.sleep(30)
        report['network_policy_in_doze'] = blocked(device)
        if not kept(device):
            raise Failure('the background service did not last into Doze')
        before = arrives(device, '/_control/dm', words, DM_DAVE)
    finally:
        device.shell('dumpsys', 'deviceidle', 'unforce', check=False)
        device.shell('dumpsys', 'battery', 'reset', check=False)
    device.key(KEY_WAKEUP)
    device.shot('lock-screen', settle=3)
    device.shell('wm', 'dismiss-keyguard')
    time.sleep(1)
    tap_it(device, words, DM_DAVE, before, 'locked')


def switch(device):
    """From a conversation, to Settings → Notifications, and its switch turned."""
    def settings_in_reach():
        found = device.find('account/settings')
        if not found:
            device.key(KEY_BACK)
        return found

    until('the way into Settings', settings_in_reach, 30, 2)
    device.tap(device.wait('the way into Settings', 'account/settings'))
    device.tap(device.scroll_to('the Notifications section', 'settings/nav/notifications', above=.8))
    device.tap(device.scroll_to('the switch', 'settings/background-connection', above=.9))


def leave_settings(device):
    for _ in range(2):
        device.key(KEY_BACK)
        time.sleep(1)


def process_gone(device, report):
    """With the connection off nothing keeps the process; the notification it
    left opens its conversation in a new one."""
    switch(device)
    until('the service and its notification gone',
          lambda: not device.service('MessageService')
          and not saying(device, 'Icebreak is connected'), 30, 1)
    device.shot('switched-off', settle=3)
    leave_settings(device)
    pid = device.app_pid()
    device.key(KEY_HOME)
    time.sleep(1)
    words = "it's Dave"
    before = arrives(device, '/_control/dm', words, DM_DAVE)
    device.shell('am', 'kill', PACKAGE)
    until('the process gone', lambda: not device.app_pid(), 30, 1)
    if not saying(device, words):
        raise Failure('the notification went with the process')
    tap_it(device, words, DM_DAVE, before, 'cold-start')
    if device.app_pid() == pid:
        raise Failure('the process was never stopped')
    report['opened_from_a_cold_start'] = True
    switch(device)
    until('the service back', lambda: kept(device), 30, 1)
    device.shot('switched-on', settle=3)
    leave_settings(device)


def walk_background(device, report):
    """From the app swiped away, signed in, with the connection kept."""
    swiped_away(device, report)
    at_home(device)
    locked_and_dozing(device, report)
    process_gone(device, report)
