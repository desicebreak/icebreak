"""What testing/android_networks.py does the same way with every network: sign
in on a form, read, send, react, open a picture, look through Settings, kill the
app and sign out, and look for secrets where none belong."""
import time

from android_device import KEY_A, KEY_CTRL, KEY_BACK, PACKAGE, SCALE, Failure, until

def keyed(start):
    return lambda element: (element.get('key') or '').startswith(start)


def labelled(key, label):
    return lambda element: element.get('key') == key and element.get('label') == label


def tile(label):
    return lambda element: (element.get('key') or '').startswith('rail/') and element.get('label') == label


def said(words):
    return lambda element: element.get('text') == words and element.get('key') != 'composer'


def keyboard(device, up=True):
    until(f'the keyboard {"coming up" if up else "going away"}',
          lambda: device.keyboard_shown() == up, 30, 1)


def fill(device, field, words):
    """Puts `words` in place of what the form's `field` holds."""
    key = f'signin/{field}'
    device.tap(device.scroll_to(f'the {field} field', key, above=.95))
    keyboard(device)
    time.sleep(1)
    device.chord(KEY_CTRL, KEY_A)
    device.type_text(words)
    if field not in ('password', 'token'):
        until(f'{words!r} in the {field} field',
              lambda: (device.find(key) or {}).get('text') == words, 30, 1)


def sign_in(device, network, fields):
    """Chooses `network` on the sign-in screen and sends its form."""
    device.wait('the sign-in screen', 'signin/card', 180)
    # Discord's way in is what a phone shows first.
    device.wait('the choice of networks', f'signin/network/{network}')
    if not device.find('signin/account'):
        raise Failure('the sign-in screen does not offer Discord first')
    device.shot(f'{network}-sign-in-first', settle=3)
    device.tap(device.wait(f'the choice of {network}', f'signin/network/{network}'))
    device.wait('its form', f'signin/{next(iter(fields))}')
    device.shot(f'{network}-form', settle=2)
    for field, words in fields.items():
        fill(device, field, words)
    device.shot(f'{network}-form-filled', settle=2)
    device.tap(device.scroll_to('the sign-in button', 'signin/login', above=.95))
    device.wait('the servers after signing in', 'rail/list', 180)


def close_conversation(device):
    for _ in range(4):
        if not device.find('composer'):
            return
        device.key(KEY_BACK)
        # Long enough for a slow page to leave: a second Back over the list it
        # leaves for would put the app away.
        try:
            device.gone('the conversation closing', 'composer', 30)
            return
        except Failure:
            continue
    raise Failure('Back did not leave the conversation')


def open_room(device, server, room):
    """Opens `room` of the server whose tile reads `server`, or of the DMs."""
    close_conversation(device)
    if server:
        device.tap(device.wait(f'the server {server}', tile(server), 120))
    else:
        device.tap(device.wait('the direct messages', 'rail/dms', 120))
    row = labelled('row', room)
    device.wait(f'{room} in the list', row, 120)
    device.shot('list', settle=3)
    device.tap(device.wait(f'{room} in the list', row))
    device.wait('the conversation', 'composer')


def send(device, words, arrived):
    """Types `words` and sends them; `arrived` says whether the server has them."""
    device.tap(device.wait('the composer', 'composer'))
    keyboard(device)
    time.sleep(2)
    device.type_text(words)
    until(f'{words!r} in the composer',
          lambda: (device.find('composer') or {}).get('text') == words, 30, 1)
    device.tap(device.wait('the send button', 'composer/send'))
    until(f'{words!r} reaching the server', arrived, 60, 2)
    device.wait('the message in the conversation', said(words), 60)
    device.key(KEY_BACK)
    keyboard_gone(device)


def keyboard_gone(device):
    """Waits for the keyboard to leave the screen, not only to be told to: on a
    slow machine it slides for seconds, and what is over it moves meanwhile."""
    keyboard(device, up=False)
    until('the keyboard off the screen', lambda: device.keyboard_top() is None, 60, 1)


def long_press(device, element):
    x, y, width, height = element['rect']
    at = [str(round((x + width / 2) * SCALE)), str(round((y + height / 2) * SCALE))]
    device.shell('input', 'swipe', *at, *at, '900')


def react(device, words, arrived):
    """Reacts to the message reading `words` with the menu's first quick one.
    The conversation is one opened since the keyboard was last used: a composer
    that kept the focus has its keyboard brought back by the press, over the
    menu."""
    long_press(device, device.wait('the message', said(words)))
    device.wait("the menu's quick reactions", 'message-menu/quick/1')
    device.shot('message-menu', settle=2)
    device.tap(device.wait("the menu's quick reactions", 'message-menu/quick/1'))
    device.wait('the reaction on the message', keyed('reaction/'), 60)
    until('the reaction reaching the server', arrived, 60, 2)
    device.shot('reacted', settle=2)


def open_picture(device):
    """Opens the conversation's picture in the viewer, and closes it."""
    picture = device.wait('the picture', keyed('image/'), 90)
    device.shot('picture-inline', settle=5)
    device.tap(picture)
    device.wait('the viewer', 'viewer')
    shown = device.wait('the picture in the viewer', 'viewer/picture')
    if min(shown['rect'][2:]) < 100:
        raise Failure(f'the viewer draws the picture at {shown["rect"][2:]}')
    device.shot('picture-open', settle=8)
    device.key(KEY_BACK)
    device.gone('the viewer closing', 'viewer', 60)


def open_section(device, page):
    """Opens `page` from Settings' list of sections."""
    key, what = f'settings/nav/{page}', f'the {page} section'
    # A tap while the list still moves stops it, or lands beside the row.
    for left in reversed(range(3)):
        # Looked for before the list is there, it would be swiped out of sight.
        row = device.wait(what, key)
        if row['rect'][1] < device.wait('the list of sections', 'settings/nav')['rect'][1]:
            device.shell('input', 'swipe', '540', '1000', '540', '2000', '400', check=False)
            time.sleep(1)
        device.tap(device.scroll_to(what, key, above=.85))
        try:
            device.gone('the list of sections', key, 20)
            return
        except Failure:
            if not left:
                raise


def settings_pages(device, name, pages):
    """A screenshot of each of `pages` of Settings."""
    close_conversation(device)
    device.tap(device.wait('the way into Settings', 'account/settings', 60))
    for page in pages:
        open_section(device, page)
        # A page slides in, and software rendering takes seconds over that.
        device.shot(f'{name}-settings-{page}', settle=8)
        device.key(KEY_BACK)
        device.wait('the list of sections', 'settings/nav/appearance')
    device.key(KEY_BACK)
    device.gone('Settings closing', 'settings/nav/appearance', 60)


def kept_where(device):
    """My Account says the login is in the phone's own store."""
    device.tap(device.wait('the way into Settings', 'account/settings', 60))
    open_section(device, 'account')
    device.scroll_to('where the login is kept',
                     lambda element: 'Android Keystore' in (element.get('text') or ''), above=.9)
    device.shot('kept-in-keystore', settle=2)
    device.key(KEY_BACK)
    device.wait('the list of sections', 'settings/nav/appearance')
    device.key(KEY_BACK)
    device.gone('Settings closing', 'settings/nav/appearance', 60)


def kill(device, **extras):
    """Ends the app's process, as Android does for memory, and starts it again."""
    pid = device.app_pid()
    device.shell('am', 'force-stop', PACKAGE)
    until('the app ending', lambda: not device.app_pid(), 30, 1)
    device.start_app(**extras)
    if device.app_pid() == pid:
        raise Failure('the app was not killed')


def sign_out(device):
    """Signs out of the account My Account shows."""
    close_conversation(device)
    device.tap(device.wait('the way into Settings', 'account/settings', 60))
    open_section(device, 'account')
    device.tap(device.scroll_to('Sign out', 'settings/signout', above=.9))


def secrets_nowhere(device, secrets):
    """None of `secrets` is in a file the app wrote, nor in the log."""
    log = (device.out / 'logcat.txt').read_text(errors='replace')
    for secret in secrets:
        # The test APK is debuggable, so the app's own folder can be read.
        found = device.shell('run-as', PACKAGE, 'grep', '-rlF', f"'{secret}'", '.', check=False)
        if found:
            raise Failure(f'a secret is in the app\'s files: {found}')
        if secret in log:
            raise Failure('a secret is in the log')


