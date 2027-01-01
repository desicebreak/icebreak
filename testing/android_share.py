"""The share and link steps of testing/android_session.py: an `icebreak:` link,
what another app shares in (before sign-in, in the background, open and
closed), addresses it must turn away, and what Icebreak shares out, picks and
photographs. Android's own screens are read with `uiautomator`.
"""
import json
import re
import shlex
import struct
import time
import urllib.request
import xml.etree.ElementTree
import zlib

from android_device import INSPECT, KEY_BACK, KEY_HOME, PACKAGE, SCALE, Failure, until

# The fake's test token, its server called "Server" and that server's #general.
TOKEN = 'icebreak-test-token'
GUILD = '1400000000000000100'
GENERAL = '1400000000000000102'
CHANNEL_LINK = f'icebreak://-/channels/{GUILD}/{GENERAL}'
INVITE_LINK = 'icebreak://-/invite/rune-test'


def start(device, action, *arguments):
    """Another app's intent, as Android resolves it to Icebreak."""
    words = ['am', 'start', '-W', '-a', f'android.intent.action.{action}', *arguments, '-p', PACKAGE]
    device.shell(' '.join(map(shlex.quote, words)))


def send_text(device, words, *arguments):
    start(device, 'SEND', '-t', 'text/plain', '--es', 'android.intent.extra.TEXT', words, *arguments)


def send_stream(device, uri, kind):
    # The grant goes with the intent's data; Icebreak reads the stream.
    start(device, 'SEND', '-t', kind, '-d', uri, '--eu', 'android.intent.extra.STREAM', uri,
          '--grant-read-uri-permission')


def test_extras(device):
    """What a cold start needs to reach the fake and be read. A test build's
    sign-in lasts while it runs, so this one starts with the fake's account."""
    return ['--es', 'ICEBREAK_DISCORD_TEST_SERVER', device.fake_url,
            '--es', 'dev.rune.INSPECT_SOCKET', f'localabstract:{INSPECT}',
            # An emulator has software video codecs only.
            '--es', 'ICEBREAK_ANDROID_SOFTWARE_VIDEO', '1',
            # Kept for a process that a tapped notification starts later.
            '--es', 'RUNE_INSPECT_SOCKET', f'localabstract:{INSPECT}']


def messages(device):
    request = urllib.request.Request(f'{device.fake_url}/api/v9/channels/{GENERAL}/messages?limit=10',
                                     headers={'Authorization': TOKEN})
    with urllib.request.urlopen(request, timeout=10) as answer:
        return json.load(answer)


def fake_holds(device, words, files=()):
    return any(message['content'] == words
               and sorted(file['filename'] for file in message['attachments']) == sorted(files)
               for message in messages(device))


def place(name):
    return lambda element: (element.get('key') or '').startswith('share/place/') and element.get('label') == name


def screen(device):
    """Android's own view of the screen, for what isn't Icebreak's."""
    text = device.shell('uiautomator dump /sdcard/ui.xml >/dev/null 2>&1; cat /sdcard/ui.xml', check=False)
    try:
        return xml.etree.ElementTree.fromstring(text)
    except xml.etree.ElementTree.ParseError:
        return None


def node(device, *names):
    """The middle of the first node with one of `names` as its text or description."""
    tree = screen(device)
    for wanted in names:
        for found in [] if tree is None else tree.iter('node'):
            if wanted in (found.get('text'), found.get('content-desc'), found.get('resource-id')):
                left, top, right, bottom = map(int, re.findall(r'\d+', found.get('bounds')))
                return (left + right) // 2, (top + bottom) // 2
    return None


def system(device, what, *names, seconds=40):
    return until(what, lambda: node(device, *names), seconds, 1.5)


def touch(device, point):
    device.shell('input', 'tap', *map(str, point))


def hold(device, point):
    device.shell('input', 'swipe', *map(str, point), *map(str, point), '1500')


def long_press(device, element):
    x, y, width, height = element['rect']
    hold(device, (round((x + width / 2) * SCALE), round((y + height / 2) * SCALE)))


def picture(device, name, colour):
    """A plain PNG in the phone's Pictures; its address in the media store."""
    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))

    width, height = 320, 200
    rows = (b'\0' + bytes(colour) * width) * height
    png = (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0))
           + chunk(b'IDAT', zlib.compress(rows)) + chunk(b'IEND', b''))
    local = device.out / name
    local.write_bytes(png)
    device.adb('push', str(local), f'/sdcard/Pictures/{name}')
    local.unlink()
    device.shell('am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE '
                 f'-d file:///sdcard/Pictures/{name}', check=False)

    def indexed():
        rows = device.shell('content query --uri content://media/external/images/media '
                            '--projection _id:_display_name')
        found = re.search(rf'_id=(\d+), _display_name={re.escape(name)}$', rows, re.MULTILINE)
        return found and f'content://media/external/images/media/{found[1]}'

    return until(f'{name} in the media store', indexed, 30, 1)


def before_sign_in(device):
    """A share that comes before anyone signed in waits, and says so."""
    device.wait('the sign-in screen', 'signin/card', 180)
    send_text(device, 'Shared before signing in')
    device.wait('the line saying it waits', 'share/signed-out')
    device.shot('share-signed-out', settle=3)


def choose_after_sign_in(device):
    device.wait('Share to after signing in', 'share', 90)
    device.shot('share-after-sign-in', settle=3)
    device.tap_until(lambda: device.wait('the way to drop it', 'share/cancel'), 'Share to closing',
                     lambda: device.elements() and not device.find('share'))


def links(device):
    """An invite's link asks first; a channel's opens it."""
    start(device, 'VIEW', '-d', INVITE_LINK)
    device.wait('the invite asking first', 'server/join-modal')
    device.shot('link-invite', settle=3)
    device.key(KEY_BACK)
    device.gone('the invite closing', 'server/join-modal')
    start(device, 'VIEW', '-d', CHANNEL_LINK)
    device.wait('the linked channel', 'composer')
    device.shot('link-channel', settle=3)


def take_to_general(device, what):
    device.wait('Share to', 'share')
    device.shot(f'share-to-{what}', settle=2)
    device.tap(device.wait('#general in Share to', place('general')))
    device.gone('Share to closing', 'share')


def shared_text(device):
    """From another app, with Icebreak in the background: in the composer, unsent."""
    words = 'Shared from another app https://example.com/a'
    device.key(KEY_HOME)
    time.sleep(2)
    send_text(device, words)
    take_to_general(device, 'text')
    until('the shared text in the composer',
          lambda: (device.find('composer') or {}).get('text') == words, 30, 1)
    device.shot('shared-text', settle=3)
    if fake_holds(device, words):
        raise Failure('shared text was sent by itself')
    device.tap(device.wait('the send button', 'composer/send'))
    until('the shared text reaching the fake', lambda: fake_holds(device, words), 30, 1)


def send_staged(device, names):
    device.tap(device.wait('the send button', 'composer/send'))
    until(f'{names} reaching the fake', lambda: fake_holds(device, '', names), 60, 1)
    device.gone('the tray emptying', 'upload/channel/tray')


def shared_picture(device, uri):
    send_stream(device, uri, 'image/png')
    take_to_general(device, 'picture')
    device.wait('the picture in the composer', 'upload/channel/tile/0')
    device.shot('shared-picture', settle=3)
    send_staged(device, ['one.png'])


def shared_two(device):
    """Two files, from Android's Files app through its own share sheet."""
    device.shell('am start -W -a android.intent.action.VIEW -t vnd.android.document/root '
                 '-d content://com.android.externalstorage.documents/root/primary')
    touch(device, system(device, 'the Pictures folder', 'Pictures'))
    hold(device, system(device, 'the first picture', 'one.png'))
    time.sleep(2)
    touch(device, system(device, 'the second picture', 'two.png'))
    time.sleep(2)
    touch(device, system(device, 'the share button', 'Share'))
    device.shot('files-share-sheet', settle=3)
    touch(device, system(device, 'Icebreak in the share sheet', 'Icebreak'))
    take_to_general(device, 'two-pictures')
    device.wait('the second picture in the composer', 'upload/channel/tile/1')
    device.shot('shared-two', settle=3)
    send_staged(device, ['one.png', 'two.png'])


def crafted(device):
    """Addresses of Icebreak's own private files, shared in: nothing happens.
    The file is there to be read, so only the screening keeps it out."""
    held = 'cache/out/planted/private.txt'
    device.shell(f"run-as {PACKAGE} sh -c 'mkdir -p cache/out/planted && echo private > {held}'")
    for uri in (f'content://{PACKAGE}.share/out/planted/private.txt',
                f'content://0@{PACKAGE}.share/out/planted/private.txt',
                f'file:///data/data/{PACKAGE}/{held}'):
        start(device, 'SEND', '-t', '*/*', '--eu', 'android.intent.extra.STREAM', uri)
        time.sleep(3)
        taken = [element.get('key') for element in device.elements()
                 if element.get('key') in ('share', 'upload/channel/tray')]
        if taken:
            raise Failure(f'{uri} was taken: {taken}')
    device.wait('the conversation still there', 'composer')


def closed(device):
    """A share and a link with Icebreak not running."""
    device.shell('am', 'force-stop', PACKAGE)
    send_text(device, 'Shared while closed', *test_extras(device))
    device.wait('Share to on a cold start', 'share', 90)
    device.shot('share-cold', settle=3)
    device.tap_until(lambda: device.wait('the way to drop it', 'share/cancel'), 'Share to closing',
                     lambda: device.elements() and not device.find('share'))
    device.shell('am', 'force-stop', PACKAGE)
    start(device, 'VIEW', '-d', CHANNEL_LINK, *test_extras(device))
    device.wait('the linked channel on a cold start', 'composer', 90)
    device.shot('link-cold', settle=3)
    if device.find(lambda element: element.get('text') == 'Mark as Read'):
        raise Failure('what was read before the restart is new again')


def photographs(device):
    """Android's photos' points in the picker, newest first."""
    tree = screen(device)
    points = []
    for found in [] if tree is None else tree.iter('node'):
        if (found.get('content-desc') or '').startswith('Photo taken on'):
            left, top, right, bottom = map(int, re.findall(r'\d+', found.get('bounds')))
            points.append(((left + right) // 2, (top + bottom) // 2))
    return points


def plus(device, row):
    device.tap(device.wait('the + menu', 'composer/tools-toggle'))
    device.tap(device.wait(row, f'composer/{row}'))


def unstage(device, count):
    for at in reversed(range(count)):
        device.tap(device.wait('a staged file\'s removal', f'upload/channel/remove/{at}'))
    device.gone('the tray emptying', 'upload/channel/tray')


def pictures(device):
    """The + menu's photo picker, then the camera app; both stage, unsent."""
    plus(device, 'photos')

    def two():
        points = photographs(device)
        return points[:2] if len(points) > 1 else None

    for point in until('two photos in the picker', two, 40, 1.5):
        touch(device, point)
        time.sleep(1)
    device.shot('photo-picker', settle=2)
    touch(device, system(device, 'the picker\'s Add', 'Add (2)'))
    device.wait('both picked pictures', 'upload/channel/tile/1')
    device.shot('photos-picked', settle=8)
    unstage(device, 2)
    plus(device, 'take-photo')
    system(device, 'the camera\'s shutter', 'Shutter')
    device.shot('camera', settle=2)

    def taken():
        # The camera drops a press while it's still starting.
        done = node(device, 'Done')
        shutter = None if done else node(device, 'Shutter')
        if shutter:
            touch(device, shutter)
            time.sleep(4)
        return done

    touch(device, until('a photo to accept', taken, 90, 1))
    # Not `device.wait`: with the camera's memory just freed, `pidof` can miss once.
    until('the photo in the composer', lambda: device.find('upload/channel/tile/0'), 90, 1)
    device.shot('photo-taken', settle=8)
    unstage(device, 1)


def chooser_shown(device):
    return 'ChooserActivity' in device.shell('dumpsys activity activities | grep -m1 ResumedActivity', check=False)


def share_sheet(device, name):
    until('the share sheet', lambda: chooser_shown(device), 30, 1)
    device.shot(name, settle=4)
    device.key(KEY_BACK)
    until('the share sheet closing', lambda: not chooser_shown(device), 30, 1)


def share_out(device):
    """A message's text, then a picture, through the system's share sheet."""
    text = device.wait('a message with text', lambda element: (element.get('text') or '').startswith('Shared from'))
    long_press(device, text)
    device.tap(device.wait('Share Text', 'message-menu/share-text'))
    share_sheet(device, 'share-out-text')
    shown = device.wait('a picture', lambda element: (element.get('key') or '').startswith('image/'))
    long_press(device, shown)
    device.tap(device.wait('Share on the picture', 'media-menu/share'))
    share_sheet(device, 'share-out-picture')


def walk(device):
    links(device)
    shared_text(device)
    one = picture(device, 'one.png', (220, 60, 60))
    picture(device, 'two.png', (60, 90, 220))
    shared_picture(device, one)
    shared_two(device)
    crafted(device)
    closed(device)
    share_out(device)
    pictures(device)
