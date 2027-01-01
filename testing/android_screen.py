"""The shared screen of scripts/test-android: in the fake's voice channel, share
the whole screen through Android's dialog, play a tone in another app, turn the
phone, share anew in its place and stop, with the fake's word on the video and
sound that reached it.
"""
import array
import math
import re
import time
import wave

from android_device import KEY_BACK, KEY_HOME, Failure, until

# FOREGROUND_SERVICE_TYPE_MICROPHONE, and _MEDIA_PROJECTION beside it.
CALLING, SHARING = 0x80, 0xa0


def streams(device):
    """What the fake has had of each of Alice's streams."""
    return device.fake_get('/_control/video')['received']


def stream(device):
    """The newest of them."""
    return streams(device)[-1]


def service_type(device):
    kind = re.search(r'isForeground=true [^\n]*types=0x([0-9a-fA-F]+)', device.service('CallService') or '')
    return kind and int(kind[1], 16)


def more_frames(device, what, least=5, seconds=30):
    """Waits for `least` frames past those that came before."""
    before = stream(device)['frames']
    until(what, lambda: stream(device)['frames'] >= before + least, seconds, .5)


def opened_sizes(device):
    """The sizes the encoder was opened at, in order, from the log."""
    log = (device.out / 'logcat.txt').read_text(errors='replace')
    log = re.sub(r'\x1b\[[0-9;]*m', '', log)
    return [(int(width), int(height)) for width, height in
            re.findall(r'encoding a share.*?size=\((\d+), (\d+)\)', log)]


def play_a_tone(device):
    """Android's own music player, on a sine of 440 Hz."""
    sine = [int(12000 * math.sin(at * 2 * math.pi * 440 / 48000)) for at in range(48000)]
    file = device.out / 'tone.wav'
    with wave.open(str(file), 'wb') as tone:
        tone.setparams((1, 2, 48000, 0, 'NONE', ''))
        tone.writeframes(array.array('h', sine * 20).tobytes())
    device.adb('push', str(file), '/sdcard/Music/tone.wav')
    device.shell('content', 'call', '--uri', 'content://media', '--method', 'scan_volume',
                 '--arg', 'external_primary')

    def listed():
        return re.search(r'_id=(\d+), _display_name=tone.wav', device.shell(
            'content', 'query', '--uri', 'content://media/external/audio/media',
            '--projection', '_id:_display_name'))

    row = until('the tone in Android\'s media', listed, 30, 1)
    device.shell('am', 'start', '-a', 'android.intent.action.VIEW', '-t', 'audio/x-wav',
                 '-d', f'content://media/external/audio/media/{row[1]}', '--grant-read-uri-permission')


def ask(device):
    """Go Live's menu and its button, which shows Android's dialog."""
    device.tap(device.wait('the share button', 'stage/share'))
    go = device.wait('the share menu\'s button', 'call/share-go')
    device.shot('share-menu', settle=2)
    device.tap(go)


def allow(device, shot=None):
    """Android's dialog, for the whole screen: Android 15 offers one app first."""
    one = until('Android\'s screen sharing dialog',
                lambda: device.system_find('A single app', 'Share one app'), 40, 1)
    device.shell('input', 'tap', *map(str, one))
    device.system_tap('the whole screen', 'Entire screen', 'Share entire screen')
    if shot:
        device.shot(shot, settle=1)
    device.system_tap('the dialog\'s yes', 'Start', 'Share screen')


def shared(device):
    """Go Live, up to the first frames at the fake."""
    before = streams(device)
    ask(device)
    allow(device, None if before else 'share-whole-screen')
    until('the stream at the fake',
          lambda: len(streams(device)) > len(before) and stream(device).get('frames'), 60, 1)
    if service_type(device) != SHARING:
        raise Failure(f'the call\'s service has type {service_type(device):#x} while the screen is shared')


def walk_screen(device, report):
    """From the call's screen, and back to it."""
    before = len(streams(device))
    ask(device)
    until('Android\'s dialog', lambda: 'MediaProjectionPermission' in device.shell(
        'dumpsys', 'activity', 'activities'), 30, 1)
    time.sleep(2)
    device.key(KEY_BACK)
    # Closed, it shares nothing, and says nothing.
    device.wait('the share button again', 'stage/share')
    time.sleep(2)
    if len(streams(device)) != before or service_type(device) != CALLING:
        raise Failure(f'a dialog closed shared the screen: {streams(device)}, type {service_type(device)}')

    shared(device)
    device.shot('sharing', settle=2)
    device.key(KEY_HOME)
    device.shell('am', 'start', '-a', 'android.settings.SETTINGS')
    more_frames(device, 'frames of another app')
    # Opus gives silence a few bytes a packet, and a tone many times that.
    report['sound_bytes_before_a_tone'] = silence = stream(device)['audioLargest']
    play_a_tone(device)
    device.shot('tone', settle=2)
    until('the tone in the stream\'s sound',
          lambda: stream(device)['audioLargest'] > max(40, 2 * silence), 20, 1)
    device.key(KEY_BACK)
    device.shell('settings', 'put', 'system', 'accelerometer_rotation', '0')
    device.shell('settings', 'put', 'system', 'user_rotation', '1')
    try:
        until('the encoder turned with the phone',
              lambda: len({width > height for width, height in opened_sizes(device)}) == 2, 30, 1)
        more_frames(device, 'frames of the turned screen')
    finally:
        device.shell('settings', 'put', 'system', 'user_rotation', '0')
    report['shared_screen'] = {
        key: value for key, value in stream(device).items()
        if key in ('codec', 'frames', 'keyframes', 'width', 'height', 'decoded', 'decodeError', 'audioPackets',
                   'audioLargest', 'undecryptable', 'audioUndecryptable')}
    report['shared_screen']['sizes'] = opened_sizes(device)
    device.launch()
    # The screen shared anew in its own place: the same stream goes on.
    before, opened = len(streams(device)), len(opened_sizes(device))
    device.tap(device.wait('the stream\'s settings', 'stage/share'))
    device.shot('stream-settings', settle=2)
    device.tap(device.wait('Change Stream', lambda element: element.get('label') == 'Change Stream'))
    allow(device)
    until('the encoder of the changed stream', lambda: len(opened_sizes(device)) > opened, 30, 1)
    more_frames(device, 'frames of the changed stream')
    if len(streams(device)) != before:
        raise Failure('changing the stream started another')
    device.tap(device.wait('the stream\'s settings', 'stage/share'))
    device.tap(device.wait('Stop Streaming', lambda element: element.get('label') == 'Stop Streaming'))
    until('the service without the screen', lambda: service_type(device) == CALLING, 20, 1)
    if 'dev.icebreak' in device.shell('dumpsys', 'media_projection').partition('Media Projection:')[2]:
        raise Failure('Android still shares the screen once the stream stopped')
    frames = stream(device)['frames']
    time.sleep(2)
    if stream(device)['frames'] != frames:
        raise Failure('frames still reach the fake once the stream stopped')
    # Another share after it asks anew, and goes with the app swiped away.
    shared(device)
