"""The call of scripts/test-android: join the fake's voice channel, go Home and
lock the screen, mute from the notification, take a phone call, leave, and
check that nothing of the call is left: no service, notification, lock, audio
mode or audio focus. Then join again and swipe the app away.
"""
import re
import time

from android_device import KEY_HOME, KEY_SLEEP, KEY_WAKEUP, PACKAGE, WIDTH, Failure, until

ALICE = '1400000000000000001'
LOUNGE = '1400000000000000103'
CALLER = '5551234'
# What a phone shows of a running call away from the call's screen.
CALL_BAR = 'call/bar'


def lounge(element):
    return (element.get('key') or '').startswith('voice/room/') and element.get('label') == 'Lounge'


def alice(device):
    """Alice's voice state as the fake has it; none while in no channel."""
    return device.fake_get('/_control/voice-states').get(ALICE)


def heard(device):
    """How many voice packets of Alice's the fake has had."""
    return sum(call['packets'] for call in device.fake_get('/_control/call-audio').values())


def held(device):
    """What the system holds for the app's call, by name; empty once it's gone."""
    found = []
    services = device.shell('dumpsys', 'activity', 'services', PACKAGE)
    if 'CallService' in services:
        kind = re.search(r'isForeground=true [^\n]*types=0x([0-9a-f]+)', services)
        found.append(f'service type {int(kind[1], 16):#x}' if kind else 'service in the background')
    notifications = device.shell('dumpsys', 'notification', '--noredact')
    if re.search(rf'NotificationRecord\([^\n]*pkg={re.escape(PACKAGE)} [^\n]*id=7102\b', notifications):
        found.append('notification')
    power = device.shell('dumpsys', 'power')
    locks = power.partition('Wake Locks: size=')[2].partition('\n\n')[0]
    for name in ('icebreak:call', 'icebreak:call-ear'):
        if f"'{name}'" in locks:
            found.append(f'wake lock {name}')
    # A lock held now is listed by itself; those let go are only counted.
    if re.search(r'^ +WifiLock\{icebreak:call ', device.shell('dumpsys', 'wifi'), re.M):
        found.append('Wi-Fi lock')
    audio = device.shell('dumpsys', 'audio')
    owner = audio.partition('- Mode owner:')[2].partition('- Mode owner stack')[0]
    if re.search(rf'Package: {re.escape(PACKAGE)}\s', owner):
        mode = re.search(r'Mode: (\w+)', owner)[1]
        found.append(mode if 'Active: true' in owner else f'{mode}, inactive')
    # A stream marked as a call's: without one Android drops the mode in seconds.
    uid = re.search(r'(?:appId|userId)=(\d+)', device.shell('dumpsys', 'package', PACKAGE))[1]
    if re.search(rf'u/pid:{uid}/\d+ state:started attr:AudioAttributes: usage=USAGE_VOICE_COMMUNICATION', audio):
        found.append('voice playback')
    if re.search(rf'source:[^\n]* -- pack: {re.escape(PACKAGE)} ', audio):
        found.append('audio focus')
    return found


CALL = {'service type 0x80', 'notification', 'wake lock icebreak:call', 'Wi-Fi lock',
        'MODE_IN_COMMUNICATION', 'audio focus', 'voice playback'}


def keep_dumps(device):
    """What the system says of the call, for when the test doesn't find it there."""
    for name in ('audio', 'wifi'):
        (device.out / f'dumpsys-{name}.txt').write_text(device.shell('dumpsys', name))


def holding(device, when):
    """Waits for all a call holds; returns it."""
    def all_of_it():
        return CALL <= set(held(device))

    try:
        until(f'the call\'s service, notification, locks and audio {when}', all_of_it, 30, 2)
    except Failure as failure:
        keep_dumps(device)
        raise Failure(f'{failure}: it holds {held(device)}') from None
    return held(device)


def let_go(device, when):
    try:
        until(f'everything of the call gone {when}', lambda: not held(device), 30, 2)
    except Failure as failure:
        raise Failure(f'{failure}: still held: {held(device)}') from None


def state(device, what, **wanted):
    def is_so():
        now = alice(device)
        return now and all(now.get(name) == value for name, value in wanted.items())

    try:
        until(what, is_so, 30, 1)
    except Failure as failure:
        raise Failure(f'{failure}: the fake has {alice(device)}') from None


def join(device, report):
    """From Home, a tap on the voice channel, and the microphone's prompt."""
    device.tap(device.wait('the voice channel', lounge))
    if 'asked_for_the_microphone' not in report:
        device.shot('microphone-asked', settle=2)
        device.system_tap('the microphone\'s prompt', 'While using the app')
        report['asked_for_the_microphone'] = True
    device.wait('the call\'s bar or screen', lambda element: element.get('key') in (CALL_BAR, 'stage/leave'))
    state(device, 'the fake seeing the call', channel=LOUNGE)


def show_call(device):
    if not device.find('stage/leave'):
        device.tap(device.wait('the call\'s bar', CALL_BAR))
    device.wait('the call\'s controls', 'stage/leave')


def actions(device):
    """The words on the call notification's buttons."""
    notifications = device.shell('dumpsys', 'notification', '--noredact')
    ours = rf'\[\d+\] "([^"]+)" -> PendingIntent\{{\w+: PendingIntentRecord\{{\w+ {re.escape(PACKAGE)} startService'
    return re.findall(ours, notifications)


def press(device, button):
    """Taps Hang up on the call's notification in the shade, or the Mute that
    mirrors it on the other side."""
    x, y = until('the call\'s notification in the shade', device.hang_up_button, 40, 1)
    device.shell('input', 'tap', str(x if button == 'hang up' else WIDTH - x), str(y))


def shade(device, name):
    def opened():
        # Android ignores this while the shade is still closing.
        device.shell('cmd', 'statusbar', 'expand-notifications')
        time.sleep(2)
        return device.hang_up_button()

    until('the shade with the call\'s notification', opened, 40, 1)
    device.shot(name, settle=0)


def close_shade(device):
    device.shell('cmd', 'statusbar', 'collapse')
    time.sleep(1)


def microphone_failures(device):
    """How often the emulator's sound driver gave the system no samples."""
    return (device.out / 'logcat.txt').read_bytes().count(b'pcm_readi failed')


def recorded(device):
    """What Android last noted of the app's recording: it goes on, and isn't
    silenced, as that of an app without the right service is."""
    uid = re.search(r'(?:appId|userId)=(\d+)', device.shell('dumpsys', 'package', PACKAGE))[1]
    audio = device.shell('dumpsys', 'audio')
    noted = re.findall(rf'\brec (\w+) [^\n]*\buid:{uid}\b([^\n]*)', audio)
    if not noted:
        (device.out / 'audio.txt').write_text(audio)
        raise Failure('Android notes no recording of the app')
    event, rest = noted[-1]
    return event in ('start', 'update') and 'not silenced' in rest


def voice_while_locked(device):
    """Locks the screen; the voice packets the fake has in 20 s. None is a
    failure, unless the emulator's microphone was the one to fail."""
    device.key(KEY_SLEEP)
    until('the screen off', lambda: 'mWakefulness=Awake' not in device.shell('dumpsys', 'power'), 20, 1)
    failures = microphone_failures(device)
    before = heard(device)
    time.sleep(20)
    holding(device, 'with the screen locked')
    state(device, 'still in the call when locked', channel=LOUNGE, self_mute=False)
    if not recorded(device):
        raise Failure('Android silenced or stopped the microphone while the screen was locked')
    packets = heard(device) - before
    if not packets and microphone_failures(device) == failures:
        raise Failure('no voice reached the fake while the screen was locked')
    return packets


def mute_from_the_lock_screen(device):
    device.key(KEY_WAKEUP)
    shade(device, 'locked')
    press(device, 'mute')
    state(device, 'muted from the locked screen', self_mute=True)
    until('Unmute on the notification', lambda: 'Unmute' in actions(device), 20, 1)
    device.shot('muted-from-the-lock-screen', settle=2)
    press(device, 'mute')
    state(device, 'unmuted from the locked screen', self_mute=False)


def in_the_background(device, report):
    """Home, then the screen locked: the call goes on, and the notification mutes it."""
    device.key(KEY_HOME)
    device.shot('home-in-a-call', settle=2)
    holding(device, 'after Home')
    # Unmuting opens the microphone again, where the emulator's own had failed.
    for _ in range(3):
        report['voice_packets_while_locked'] = packets = voice_while_locked(device)
        mute_from_the_lock_screen(device)
        if packets:
            break
        print('test-android: the emulator\'s microphone failed; opening it again', flush=True)
    else:
        # Its driver gives nothing for the rest of some runs. Android let the
        # app record all along, which is what the locked screen puts in doubt.
        print('test-android: the emulator\'s microphone stayed dead; no voice packets were counted '
              'with the screen locked', flush=True)
    device.shell('wm', 'dismiss-keyguard')
    close_shade(device)


def activities(device):
    """The app's activities, each by the identity Android gives it."""
    listed = device.shell('dumpsys', 'activity', 'activities')
    return set(re.findall(rf'ActivityRecord\{{(\w+) u\d+ {re.escape(PACKAGE)}/', listed))


def return_from_the_notification(device):
    """A tap on the notification itself brings back the window that has the
    call: the activity there was, on the call's screen, and no second one."""
    before = activities(device)
    shade(device, 'notification-to-return')
    _, y = until('the call\'s notification in the shade', device.hang_up_button, 40, 1)
    # The notification's own text, above its buttons.
    device.shell('input', 'tap', str(WIDTH // 2), str(y - 125))
    until('Icebreak in front again', lambda: PACKAGE in device.shell(
        'dumpsys activity activities | grep -m1 ResumedActivity', check=False), 30, 1)
    device.wait('the call\'s screen again', 'stage/leave')
    device.shot('back-from-the-notification', settle=3)
    after = activities(device)
    if len(before) != 1 or after != before:
        raise Failure(f'the notification opened activity {after}, where {before} had the call')
    state(device, 'still in the call on return', channel=LOUNGE)
    device.key(KEY_HOME)
    time.sleep(1)


def phone_call(device):
    """A phone call ringing takes the sound; declined, the call has it back."""
    device.adb('emu', 'gsm', 'call', CALLER)
    try:
        state(device, 'deafened while a phone rings', self_deaf=True, self_mute=True)
        device.shot('phone-ringing', settle=2)
    finally:
        device.adb('emu', 'gsm', 'cancel', CALLER)
    state(device, 'heard again after the phone call', self_deaf=False, self_mute=False)


def volume_keys(device):
    """Which volume the keys change during a call, with the app out of sight."""
    def volumes():
        audio = device.shell('dumpsys', 'audio')
        found = {}
        for stream in ('STREAM_VOICE_CALL', 'STREAM_MUSIC'):
            part = audio.partition(f'- {stream}:')[2].partition('- STREAM_')[0]
            current = re.search(r'streamVolume:(\d+)', part)
            found[stream] = current and int(current[1])
        return found

    before = volumes()
    device.key(25)  # KEYCODE_VOLUME_DOWN
    time.sleep(2)
    after = volumes()
    return {stream: [before[stream], after[stream]] for stream in before}


def leave_from_the_notification(device):
    device.key(KEY_HOME)
    time.sleep(1)
    shade(device, 'notification')
    press(device, 'hang up')
    until('the fake seeing Alice leave', lambda: alice(device) is None, 30, 1)
    let_go(device, 'after leaving from the notification')
    close_shade(device)


def swipe_away(device):
    """The app swiped away from the recent apps takes its call with it."""
    device.key(187)  # KEYCODE_APP_SWITCH
    time.sleep(3)
    device.shot('recent-apps')
    device.shell('input', 'swipe', '540', '1200', '540', '100', '150')
    until('the fake seeing Alice gone with the app', lambda: alice(device) is None, 40, 1)
    let_go(device, 'after the app was swiped away')


def walk_call(device, report):
    """From the servers' Home, signed in."""
    join(device, report)
    show_call(device)
    holding(device, 'in the call')
    device.shot('call', settle=3)
    # Deafening nothing and unmuting: the microphone opens.
    mute = device.wait('the mute button', 'stage/mute')
    if alice(device)['self_mute']:
        device.tap(mute)
    state(device, 'unmuted', self_mute=False)
    device.shot('unmuted', settle=3)
    in_the_background(device, report)
    return_from_the_notification(device)
    phone_call(device)
    report['volume_down_in_a_call'] = volume_keys(device)
    leave_from_the_notification(device)

    device.launch()
    device.wait('the app again', lambda element: element.get('key') in ('stage/join', 'rail/list'))
    device.shot('left', settle=3)
    if device.find('stage/join'):
        device.tap(device.wait('the way back', 'mobile/back'))
    join(device, report)
    holding(device, 'in the second call')
    swipe_away(device)
