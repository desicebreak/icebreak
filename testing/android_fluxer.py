"""The Fluxer walk of testing/android_networks.py, against testing/fake_fluxer.ts:
sign in, read, send, react, open a picture, kill the app and sign out."""
import contextlib
import json
import subprocess
import urllib.request

import android_network_steps as steps
from android_device import ROOT, Failure, free_port, stop, until

ACCOUNT, USERNAME = '72', 'phone'
PASSWORD = 'phone-test-only-password'
TOKEN = 'phone-test-only-session-token'
# The fake's first guild, its #general, and a direct message with user 99.
GUILD, GENERAL, DM = f'guild of {ACCOUNT}', '10', '900'


class Fake:
    def __init__(self, out):
        port = free_port()
        self.url = f'http://127.0.0.1:{port}'
        self.port = port
        self.process = subprocess.Popen(
            ['bun', str(ROOT / 'testing/fake_fluxer.ts'), '--port', str(port)],
            stdout=(out / 'fake-fluxer.log').open('wb'), stderr=subprocess.STDOUT,
            start_new_session=True)

        def healthy():
            if self.process.poll() is not None:
                raise Failure(f'the fake Fluxer did not start; see {out / "fake-fluxer.log"}')
            with contextlib.suppress(OSError):
                urllib.request.urlopen(f'{self.url}/_control/health', timeout=1)
                return True

        until('the fake Fluxer', healthy, 30)

    def post(self, path, body):
        call = urllib.request.Request(f'{self.url}{path}', data=json.dumps(body).encode(),
                                      method='POST')
        with urllib.request.urlopen(call, timeout=10) as answer:
            return json.load(answer)

    def messages(self, channel):
        call = urllib.request.Request(f'{self.url}/api/v1/channels/{channel}/messages?limit=20',
                                      headers={'Authorization': TOKEN})
        with urllib.request.urlopen(call, timeout=10) as answer:
            return json.load(answer)

    def fill(self):
        self.post('/_control/users', {'id': ACCOUNT, 'username': USERNAME,
                                      'password': PASSWORD, 'token': TOKEN})
        self.post('/_control/dm', {'account': ACCOUNT, 'channel': DM, 'user': '99'})
        for channel, content, picture in ((GENERAL, 'hello from a friend', True),
                                          (DM, 'a direct hello', False)):
            self.post('/_control/message', {'account': ACCOUNT, 'channel': channel, 'author': '99',
                                            'content': content, 'picture': picture})

    def sent(self, words):
        return any(message['content'] == words for message in self.messages(GENERAL))

    def reacted(self):
        return any(reaction['me'] for message in self.messages(GENERAL)
                   for reaction in message['reactions'])


def conversations(device, fake):
    steps.open_room(device, GUILD, 'general')
    device.shot('fluxer-room', settle=5)
    steps.open_picture(device)
    steps.send(device, 'sent from the phone', lambda: fake.sent('sent from the phone'))
    steps.open_room(device, GUILD, 'general')
    steps.react(device, 'sent from the phone', fake.reacted)
    steps.open_room(device, None, 'User 99')
    device.wait('the direct message', steps.said('a direct hello'), 90)
    device.shot('fluxer-dm', settle=3)
    steps.close_conversation(device)


def walk(device, report):
    fake = Fake(device.out)
    try:
        fake.fill()
        # The same port on both sides, so the instance's addresses are its own.
        device.link('reverse', f'tcp:{fake.port}', f'tcp:{fake.port}')
        server = {'ICEBREAK_FLUXER_TEST_SERVER': fake.url}
        # Started again, told of the instance it may reach without TLS.
        steps.kill(device, **server)
        steps.sign_in(device, 'fluxer', {'instance': fake.url, 'identity': USERNAME,
                                         'password': PASSWORD})
        device.wait('the guild after signing in', steps.tile(GUILD), 120)
        device.shot('fluxer-home', settle=5)
        conversations(device, fake)
        steps.settings_pages(device, 'fluxer', ['account', 'appearance'])
        steps.kept_where(device)
        steps.kill(device, **server)
        device.wait('the guild after the app was killed', steps.tile(GUILD), 180)
        steps.open_room(device, GUILD, 'general')
        device.wait('the message sent before the kill', steps.said('sent from the phone'), 90)
        device.shot('fluxer-after-kill', settle=3)
        steps.secrets_nowhere(device, [PASSWORD, TOKEN])
        steps.sign_out(device)
        device.wait('the sign-in screen', 'signin/card', 90)
        device.shot('fluxer-signed-out', settle=3)
        steps.kill(device, **server)
        device.wait('the sign-in screen', 'signin/card', 120)
        if device.find(steps.tile(GUILD)):
            raise Failure('Fluxer came back after signing out')
        report['fluxer'] = 'passed'
    finally:
        stop(fake.process)
