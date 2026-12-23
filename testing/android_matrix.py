"""The Matrix walk of testing/android_networks.py, against the local homeserver
of scripts/test-stack: a friend made through its API writes to a new account,
which signs in on the phone, reads, sends, reacts, opens a picture, finds no
call to join in a voice channel, is killed and finds itself signed in, links a
Discord account beside it and signs out."""
import json
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

import android_network_steps as steps
from android_device import KEY_BACK, ROOT, Failure

HOMESERVER, PORT = 'http://localhost:18008', 18008
PASSWORD = 'phone-test-only-password'
# The fake Discord's test token, as testing/android_session.py pastes it.
DISCORD_TOKEN = 'icebreak-test-token'


def request(method, path, body=None, token=None, raw=None, kind='application/json'):
    headers = {'Content-Type': kind}
    if token:
        headers['Authorization'] = f'Bearer {token}'
    data = raw if raw is not None else None if body is None else json.dumps(body).encode()
    call = urllib.request.Request(HOMESERVER + path, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(call, timeout=20) as answer:
            return json.load(answer)
    except urllib.error.HTTPError as error:
        raise Failure(f'the homeserver: {method} {path} answered {error.code}: '
                      f'{error.read().decode(errors="replace")[:200]}') from None


def reachable():
    try:
        with urllib.request.urlopen(f'{HOMESERVER}/_matrix/client/versions', timeout=3):
            return True
    except OSError:
        return False


class Person:
    def __init__(self, name):
        self.name = name
        self.id = f'@{name}:synapse'
        self.sent = 0
        # A device of the test's own, for what it does through the API.
        answer = request('POST', '/_matrix/client/v3/register', {
            'username': name, 'password': PASSWORD, 'auth': {'type': 'm.login.dummy'}})
        self.token = answer['access_token']

    def call(self, method, path, body=None):
        return request(method, f'/_matrix/client/v3{path}', body, self.token)

    def say(self, room, content):
        self.sent += 1
        room = urllib.parse.quote(room)
        return self.call('PUT', f'/rooms/{room}/send/m.room.message/{time.time_ns()}', content)

    def events(self, room):
        """The room's latest events, newest first."""
        room = urllib.parse.quote(room)
        return self.call('GET', f'/rooms/{room}/messages?dir=b&limit=30')['chunk']


class World:
    """A friend's space with an encrypted room, and a DM, both with the account
    the phone signs in to."""

    def __init__(self):
        unique = time.strftime('%H%M%S') + str(time.time_ns() % 1000)
        self.phone = Person(f'phone{unique}')
        self.friend = Person(f'friend{unique}')
        encrypted = {'type': 'm.room.encryption', 'state_key': '',
                     'content': {'algorithm': 'm.megolm.v1.aes-sha2'}}
        self.space = self.create({'name': 'Phone Space', 'preset': 'private_chat',
                                  'creation_content': {'type': 'm.space'}})
        self.room = self.create({'name': 'phone-room', 'preset': 'private_chat',
                                 'initial_state': [encrypted]})
        self.friend.call('PUT', f'/rooms/{urllib.parse.quote(self.space)}/state/m.space.child/'
                                f'{urllib.parse.quote(self.room)}', {'via': ['synapse']})
        self.lounge = self.create({
            'name': 'lounge', 'preset': 'private_chat',
            'creation_content': {'type': 'org.matrix.msc3417.call'},
            'initial_state': [encrypted, {
                'type': 'm.rtc.slot', 'state_key': 'm.call#ROOM',
                'content': {'status': 'open', 'application': {'type': 'm.call'},
                            'encryption': {'type': 'm.per_member'}}}]})
        self.friend.call('PUT', f'/rooms/{urllib.parse.quote(self.space)}/state/m.space.child/'
                                f'{urllib.parse.quote(self.lounge)}', {'via': ['synapse']})
        self.dm = self.create({'preset': 'trusted_private_chat', 'is_direct': True,
                               'initial_state': [encrypted]})
        for room in (self.space, self.room, self.lounge, self.dm):
            self.phone.call('POST', f'/join/{urllib.parse.quote(room)}', {})
        user = urllib.parse.quote(self.phone.id)
        self.phone.call('PUT', f'/user/{user}/account_data/m.direct', {self.friend.id: [self.dm]})
        self.friend.say(self.room, {'msgtype': 'm.text', 'body': 'hello from a friend'})
        picture = (ROOT / 'assets/images/icebreak.png').read_bytes()
        uploaded = request('POST', '/_matrix/media/v3/upload?filename=picture.png',
                           token=self.friend.token, raw=picture, kind='image/png')
        self.friend.say(self.room, {
            'msgtype': 'm.image', 'body': 'picture.png', 'url': uploaded['content_uri'],
            'info': {'mimetype': 'image/png', 'size': len(picture), 'w': 256, 'h': 256}})
        self.friend.say(self.dm, {'msgtype': 'm.text', 'body': 'a direct hello'})

    def create(self, body):
        return self.friend.call('POST', '/createRoom', {**body, 'invite': [self.phone.id]})['room_id']

    def got(self, room, kind):
        return any(event['type'] == kind and event['sender'] == self.phone.id
                   for event in self.friend.events(room))


def signed_in(device):
    device.wait('the space after signing in', steps.tile('Phone Space'), 180)
    device.shot('matrix-home', settle=5)


def conversations(device, world):
    steps.open_room(device, 'Phone Space', 'phone-room')
    device.wait("the friend's message", steps.said('hello from a friend'), 90)
    device.shot('matrix-room', settle=5)
    steps.open_picture(device)
    steps.send(device, 'sent from the phone', lambda: world.got(world.room, 'm.room.encrypted'))
    device.shot('matrix-sent', settle=2)
    steps.open_room(device, 'Phone Space', 'phone-room')
    steps.react(device, 'hello from a friend', lambda: world.got(world.room, 'm.reaction'))
    steps.open_room(device, None, world.friend.name)
    device.wait('the direct message', steps.said('a direct hello'), 90)
    device.shot('matrix-dm', settle=3)
    steps.close_conversation(device)


def voice_channel(device, world):
    """A voice channel opens as a room to read, with no call to join."""
    steps.open_room(device, 'Phone Space', 'lounge')
    device.shot('matrix-voice-channel', settle=3)
    if device.find(steps.keyed('voice/')):
        raise Failure('the voice channel offers a call')
    steps.close_conversation(device)


def link_discord(device):
    """A Discord account beside Matrix, from Settings, as on the desktop."""
    device.tap(device.wait('the way into Settings', 'account/settings', 60))
    device.tap(device.scroll_to('the Discord section', 'settings/nav/discord', above=.85))
    device.wait("Discord's way in", 'signin/account')
    device.shot('matrix-link-discord', settle=3)
    # A slow emulator drops characters, and a hidden field doesn't show which:
    # the fake refuses the token then, and it's typed again.
    for left in reversed(range(3)):
        steps.fill(device, 'token', DISCORD_TOKEN)
        # The keyboard's Go links.
        device.key(66)
        try:
            device.wait('the linked page', 'settings/discord/unlink/button', 60)
            break
        except Failure:
            if not left or not device.find('signin/token'):
                raise
    device.shot('matrix-discord-linked', settle=3)
    device.key(KEY_BACK)
    device.wait('the list of sections', 'settings/nav/appearance')
    device.key(KEY_BACK)
    device.gone('Settings closing', 'settings/nav/appearance', 60)


def both(device):
    device.wait("Matrix's space", steps.tile('Phone Space'), 180)
    device.wait("Discord's server", steps.tile('Server'), 120)
    device.shot('two-networks', settle=5)


def walk(device, report):
    world = World()
    device.adb('reverse', f'tcp:{PORT}', f'tcp:{PORT}')
    steps.sign_in(device, 'matrix', {'homeserver': HOMESERVER, 'username': world.phone.id,
                                     'password': PASSWORD})
    signed_in(device)
    conversations(device, world)
    voice_channel(device, world)
    steps.settings_pages(device, 'matrix', ['account', 'appearance', 'notifications', 'voice'])
    steps.kept_where(device)
    steps.kill(device)
    signed_in(device)
    steps.open_room(device, 'Phone Space', 'phone-room')
    device.wait('the message sent before the kill', steps.said('sent from the phone'), 120)
    device.shot('matrix-after-kill', settle=3)
    steps.close_conversation(device)
    link_discord(device)
    both(device)
    steps.secrets_nowhere(device, [PASSWORD, 'syt_', DISCORD_TOKEN])
    # My Account's sign-out is Matrix's: Discord stays. With a test server set
    # Discord keeps its login in memory, so no kill comes between.
    steps.sign_out(device)
    device.gone("Matrix's space going", steps.tile('Phone Space'), 60)
    device.wait('Discord staying', steps.tile('Server'), 60)
    device.shot('matrix-signed-out', settle=5)
    steps.kill(device)
    device.wait('the sign-in screen, Matrix signed out for good', 'signin/card', 180)
    device.shot('matrix-gone-after-kill', settle=3)
    report['matrix'] = 'passed'
