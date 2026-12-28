"""The password walk of testing/android_networks.py, against testing/fake_discord.ts:
an email address and a password typed on the phone, the captcha Discord asks for
over the window, an authenticator's code, and the servers. No token is typed."""
import base64
import json
import os
import socket
import struct
import time
import urllib.request

from android_device import KEY_BACK, PACKAGE, Failure, free_port, until

# testing/fake_discord/api/sign_in.ts.
LOGIN, PASSWORD, CODE = 'alice@example.com', 'fake-password-for-tests', '123456'
# Android freezes a process in the background some ten seconds after it left.
FROZEN_AFTER = 15


def pages(device):
    """The web views' pages, from the debugging socket a debuggable app's have."""
    try:
        port = free_port()
        device.adb('forward', f'tcp:{port}',
                   f'localabstract:webview_devtools_remote_{device.app_pid()}')
        with urllib.request.urlopen(f'http://127.0.0.1:{port}/json', timeout=5) as answer:
            return port, [page for page in json.load(answer) if '/captcha/' in page['url']]
    except OSError:
        return None, []


def evaluate(port, page, script):
    """Runs `script` in `page` through Chrome's debugging protocol, over a
    WebSocket: one masked text frame out, and one back."""
    with socket.create_connection(('127.0.0.1', port), timeout=20) as link:
        path = '/' + page['webSocketDebuggerUrl'].split('/', 3)[3]
        key = base64.b64encode(os.urandom(16)).decode()
        link.sendall((f'GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\n'
                      f'Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\n'
                      'Sec-WebSocket-Version: 13\r\n\r\n').encode())
        read = link.makefile('rb')
        status = read.readline()
        if b'101' not in status:
            raise Failure(f'the web view took no debugger: {status}')
        while read.readline().strip():
            pass
        body = json.dumps({'id': 1, 'method': 'Runtime.evaluate',
                           'params': {'expression': script}}).encode()
        mask = os.urandom(4)
        link.sendall(struct.pack('>BBH', 0x81, 0x80 | 126, len(body)) + mask
                     + bytes(byte ^ mask[at % 4] for at, byte in enumerate(body)))
        size = read.read(2)[1]
        if size == 126:
            size = struct.unpack('>H', read.read(2))[0]
        return json.loads(read.read(size))


def one_page(device):
    port, found = until('the captcha over the window',
                        lambda: next((it for it in [pages(device)] if it[1]), None), 60, 1)
    return port, found[0]


def in_front(device):
    resumed = [line for line in device.shell('dumpsys', 'activity', 'activities').splitlines()
               if 'topResumedActivity' in line]
    return any(PACKAGE in line for line in resumed)


def field(device, key, words):
    device.tap(device.scroll_to(key, key, above=.6))
    until('the keyboard', device.keyboard_shown, 30, 1)
    device.type_text(words)


def walk(device, report):
    asked = json.dumps({'captcha': True, 'mfa': ['totp']}).encode()
    call = urllib.request.Request(f'{device.fake_url}/_control/password-login',
                                  data=asked, method='POST')
    urllib.request.urlopen(call, timeout=10).close()
    device.wait('the sign-in screen', 'signin/card', 180)
    device.tap(device.wait('the choice of Discord', 'signin/network/discord'))
    field(device, 'signin/account', LOGIN)
    field(device, 'signin/password', PASSWORD)
    device.shot('password-typed', settle=2)
    device.tap(device.scroll_to('the sign-in button', 'signin/login', above=.6))

    one_page(device)
    if not in_front(device):
        raise Failure('the captcha put Icebreak in the background')
    device.shot('password-captcha', settle=3)
    # Closed by hand, it can be opened again.
    device.key(KEY_BACK)
    until('Back closing the captcha', lambda: not pages(device)[1], 20, 1)
    device.shot('password-captcha-closed', settle=1)
    device.tap(device.scroll_to('the captcha again', 'signin/captcha', above=.9))
    port, page = one_page(device)
    # As long as a person takes over one, and past Android's freeze.
    time.sleep(FROZEN_AFTER)
    # hCaptcha is out of the emulator's reach: this is what it calls once solved.
    evaluate(port, page, 'solved("solved")')
    until('the solved captcha closing', lambda: not pages(device)[1], 20, 1)

    field(device, 'signin/otp', CODE)
    device.shot('password-code', settle=2)
    device.tap(device.scroll_to('the code\'s button', 'signin/verify', above=.6))
    device.wait('the servers', 'rail/list', 90)
    device.shot('password-home', settle=3)
    sent = device.fake_get('/_control/password-logins')
    if not any(one.get('captcha_key') == 'solved' and one.get('password_matches') for one in sent):
        raise Failure(f'the fake got no solved captcha with the password: {sent}')
    report['password'] = [one['path'] for one in sent]
    if PASSWORD in (device.out / 'logcat.txt').read_text(errors='replace'):
        raise Failure('the password is in the log')
