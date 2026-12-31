"""A headless Android emulator, and Icebreak's test APK on it, for testing/android_session.py.

The emulator has a phone's screen (1080x2400 at 420 dpi) and a network that
reaches this machine alone: a firewall in the guest rejects everything but
loopback, which `adb reverse` carries testing/fake_discord.ts over, and UDP to
the emulator's name for this machine, which carries a call's voice. So nothing
the app does can leave the machine. The screen is read through Rune's inspect
socket, which only a `scripts/build-android --test` APK opens, and driven with
`adb shell input`: taps and swipes, keys of Android's keyboard, and hardware key
events. Android's own screens are read with `uiautomator`.
"""
import contextlib
import html
import json
import os
import re
import shutil
import signal
import socket
import struct
import subprocess
import threading
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PACKAGE = 'dev.icebreak.mobile'
ACTIVITY = f'{PACKAGE}/dev.icebreak.IcebreakActivity'
IMAGE = 'system-images;android-35;default;x86_64'
AVD = 'icebreak-test'
CONSOLE_PORT = 5580
SERIAL = f'emulator-{CONSOLE_PORT}'
WIDTH, HEIGHT, DENSITY = 1080, 2400, 420
# A point of Rune's is this many pixels, at Android's 160 per inch to a point.
SCALE = DENSITY / 160
# The guest's memory, and the most of this machine's the emulator's whole process may take.
GUEST_MIB = 1280
LIMIT = '3G'
# No emulator is booted with less than this much memory free.
FLOOR_MIB = 5 * 1024
INSPECT = 'icebreak-inspect'
KEY_A, KEY_CTRL = 29, 113
KEY_BACK, KEY_HOME, KEY_ENTER, KEY_SHIFT = 4, 3, 66, 59
KEY_SLEEP, KEY_WAKEUP = 223, 224
# The emulator's name, in the guest, for this machine's loopback.
HOST = '10.0.2.2'
# What the guest may send, in order: nothing else leaves it.
FIREWALL = (
    'iptables -w -A OUTPUT -o lo -j ACCEPT',
    f'iptables -w -A OUTPUT -d {HOST} -p udp -j ACCEPT',
    'iptables -w -A OUTPUT -j REJECT',
    'ip6tables -w -A OUTPUT -o lo -j ACCEPT',
    'ip6tables -w -A OUTPUT -j REJECT',
)
# Where Android's own keyboard has its keys on this screen, in pixels: each
# row's letters with the first one's centre, one key apart; then the space bar,
# and the key at the lower right: Return, or Next or Go.
KEY_ROWS = (('qwertyuiop', 55, 1690), ('asdfghjkl', 108, 1850), ('zxcvbnm', 216, 2015))
KEY_PITCH, SPACE_BAR, RETURN_KEY = 108, (540, 2180), (995, 2180)
# What adb says when its connection to the emulator is gone, before it does anything.
LOST = (b'device offline', f"device '{SERIAL}' not found".encode(), b'no devices/emulators found')
# What only reads the device, so is safe to ask again where the connection went
# while it ran: adb then exits with 255 and says nothing.
READS = ('dumpsys', 'cat', 'getprop', 'pidof', 'ls', 'getconf')


def lost(arguments, done):
    """Whether `done` is of a command that adb lost and can be given again."""
    if any(words in done.stderr for words in LOST):
        return True
    if arguments[0] in ('reverse', 'forward') and b'error: closed' in done.stderr:
        return True
    command = ' '.join(arguments[1:]) if arguments[:1] == ('shell',) else ''
    return done.returncode == 255 and not done.stderr.strip() and command.startswith(READS)


class Failure(Exception):
    """A step that did not happen, said in words for the person running it."""


def available_mib():
    for line in Path('/proc/meminfo').read_text().splitlines():
        if line.startswith('MemAvailable:'):
            return int(line.split()[1]) // 1024
    raise Failure('/proc/meminfo has no MemAvailable')


def free_port():
    with socket.socket() as probe:
        probe.bind(('127.0.0.1', 0))
        return probe.getsockname()[1]


def until(what, check, seconds, pause=.5):
    """`check`'s first truthy answer within `seconds`; fails naming `what`."""
    deadline = time.monotonic() + seconds
    while True:
        answer = check()
        if answer:
            return answer
        if time.monotonic() > deadline:
            raise Failure(f'{what}: not within {seconds} s')
        time.sleep(pause)


def stop(process):
    if process is None or process.poll() is not None:
        return
    with contextlib.suppress(ProcessLookupError):
        os.killpg(process.pid, signal.SIGTERM)
    try:
        process.wait(15)
    except subprocess.TimeoutExpired:
        with contextlib.suppress(ProcessLookupError):
            os.killpg(process.pid, signal.SIGKILL)
        process.wait(15)


def limited():
    """The command prefix that holds the emulator to `LIMIT` of memory, where
    a user's systemd can; empty elsewhere."""
    prefix = ['systemd-run', '--user', '--scope', '--quiet', '-p', f'MemoryMax={LIMIT}',
              # Past the limit it swaps, as far as this, rather than die: its graphics grow as it runs.
              '-p', 'MemorySwapMax=2G', '--']
    if not shutil.which('systemd-run'):
        return []
    probe = subprocess.run([*prefix, 'true'], capture_output=True)
    return prefix if probe.returncode == 0 else []


def group_mib(group):
    """The resident memory of every process in the process group `group`."""
    total = 0
    for entry in Path('/proc').iterdir():
        if not entry.name.isdigit():
            continue
        try:
            if os.getpgid(int(entry.name)) != group:
                continue
            for line in (entry / 'status').read_text().splitlines():
                if line.startswith('VmRSS:'):
                    total += int(line.split()[1])
        except (OSError, ValueError):
            continue
    return total // 1024


class Device:
    """The emulator, the fake and the app, all stopped on leaving the `with`."""

    def __init__(self, out):
        self.out = out
        self.emulator = self.fake = self.logcat = None
        self.linking = threading.Lock()
        self.peak_mib = 0
        self.shots = []
        self.inspect_port = None
        self.fake_url = None
        # The ports passed through adb, as the arguments that pass them.
        self.links = []
        home = ROOT / 'target/android-avd'
        self.env = dict(os.environ, ANDROID_USER_HOME=str(home), ANDROID_AVD_HOME=str(home / 'avd'))
        # A Nix dev shell around this one names libraries the emulator must not load.
        self.env.pop('LD_LIBRARY_PATH', None)

    def __enter__(self):
        self.out.mkdir(parents=True, exist_ok=True)
        for old in [*self.out.glob('*.png'), *self.out.glob('*.json')]:
            old.unlink()
        try:
            self.boot()
        except BaseException:
            self.close()
            raise
        return self

    def __exit__(self, *exception):
        self.close()

    def run_adb(self, *arguments, timeout=120):
        return subprocess.run(['adb', '-s', SERIAL, *arguments], capture_output=True,
                              env=self.env, timeout=timeout)

    def adb(self, *arguments, check=True, timeout=120):
        done = self.run_adb(*arguments, timeout=timeout)
        for _ in range(5):
            if not (done.returncode and self.links and lost(arguments, done)):
                break
            self.relink()
            done = self.run_adb(*arguments, timeout=timeout)
        if check and done.returncode:
            raise Failure(f'adb {" ".join(arguments)}: {done.stderr.decode(errors="replace").strip()}')
        return done.stdout

    def link(self, *arguments):
        """Passes a port through adb (`reverse` or `forward`), and again
        whenever adb loses the emulator."""
        self.adb(*arguments)
        self.links.append(arguments)

    def relink(self):
        """Waits for the emulator adb lost, as it does for a second now and
        then, and passes the ports through again, which adb forgets with it."""
        with self.linking:
            print('android: adb lost the emulator; passing the ports through again', flush=True)
            try:
                self.run_adb('wait-for-device', timeout=60)
            except subprocess.TimeoutExpired:
                raise Failure('adb lost the emulator, which did not come back within 60 s') from None
            for arguments in self.links:
                done = self.run_adb(*arguments)
                if done.returncode and lost(arguments, done):
                    time.sleep(1)
                    return  # Lost once more, which the caller's next try finds.
                if done.returncode:
                    raise Failure(f'adb {" ".join(arguments)}: {done.stderr.decode(errors="replace").strip()}')
            if self.logcat and self.logcat.poll() is not None:
                self.follow_log('ab')

    def follow_log(self, mode):
        """Writes Android's log to logcat.txt, from what it still holds. It
        ends when adb loses the emulator, which says so between commands too."""
        self.logcat = subprocess.Popen(['adb', '-s', SERIAL, 'logcat', '-v', 'threadtime'], env=self.env,
                                       stdout=(self.out / 'logcat.txt').open(mode),
                                       start_new_session=True)
        threading.Thread(target=self.watch_link, args=(self.logcat,), daemon=True).start()

    def watch_link(self, log):
        log.wait()
        # One that end_log stopped isn't `logcat` any more.
        if self.logcat is log:
            try:
                self.relink()
            except Failure as failure:
                print(f'android: {failure}', flush=True)

    def end_log(self):
        log, self.logcat = self.logcat, None
        stop(log)

    def shell(self, *arguments, check=True):
        return self.adb('shell', *arguments, check=check).decode(errors='replace').strip()

    def create_avd(self):
        avd = Path(self.env['ANDROID_AVD_HOME'])
        avd.mkdir(parents=True, exist_ok=True)
        subprocess.run(['avdmanager', 'create', 'avd', '--force', '-n', AVD, '-k', IMAGE, '-d', 'pixel_6'],
                       input=b'no\n', env=self.env, check=True, stdout=subprocess.DEVNULL)
        config = avd / f'{AVD}.avd/config.ini'
        settings = dict(line.split('=', 1) for line in config.read_text().splitlines() if '=' in line)
        settings.update({
            'hw.lcd.width': str(WIDTH), 'hw.lcd.height': str(HEIGHT), 'hw.lcd.density': str(DENSITY),
            'hw.ramSize': str(GUEST_MIB),
            # A phone has no keyboard of its own: Android's comes up, and takes room.
            'hw.keyboard': 'no',
            'skin.name': f'{WIDTH}x{HEIGHT}', 'skin.path': f'{WIDTH}x{HEIGHT}',
        })
        config.write_text(''.join(f'{key}={value}\n' for key, value in settings.items()))

    def boot(self):
        free = available_mib()
        if free < FLOOR_MIB:
            raise Failure(f'{free} MiB of memory is free, and the emulator needs {FLOOR_MIB}')
        if not os.access('/dev/kvm', os.R_OK | os.W_OK):
            raise Failure('/dev/kvm cannot be opened: the x86_64 emulator needs KVM')

        def free_serial():
            listed = subprocess.run(['adb', 'devices'], capture_output=True, env=self.env)
            return SERIAL not in listed.stdout.decode()

        # One that is shutting down, or another run's, which this waits for.
        try:
            until(f'{SERIAL} being free', free_serial, 900, 5)
        except Failure:
            raise Failure(f'{SERIAL} is already running; stop it with '
                          f'`adb -s {SERIAL} emu kill`') from None
        self.create_avd()
        command = [*limited(), 'emulator', '-avd', AVD, '-port', str(CONSOLE_PORT), '-no-window',
                   '-no-audio', '-no-snapshot', '-no-boot-anim', '-wipe-data',
                   '-gpu', 'lavapipe', '-cores', '4',
                   # Past the emulator, which raises a smaller -memory to 2560 MiB for this image.
                   '-qemu', '-m', str(GUEST_MIB)]
        self.emulator = subprocess.Popen(command, env=self.env, start_new_session=True,
                                         stdout=(self.out / 'emulator.log').open('wb'),
                                         stderr=subprocess.STDOUT)
        threading.Thread(target=self.measure, daemon=True).start()

        def booted():
            if self.emulator.poll() is not None:
                raise Failure(f'the emulator ended with {self.emulator.returncode}; '
                              f'see {self.out / "emulator.log"}')
            return self.shell('getprop', 'sys.boot_completed', check=False) == '1'

        until('the emulator booting', booted, 420, 2)
        # Android calls itself booted before its phone service runs, which `svc data` asks.
        until('Android\'s phone service',
              lambda: self.shell('service', 'check', 'phone', check=False).endswith(': found'), 60, 1)
        # Android's own apps stall on a software GPU; their dialogs would cover ours.
        self.shell('settings', 'put', 'global', 'hide_error_dialogs', '1')
        self.shell('svc', 'wifi', 'disable')
        self.shell('svc', 'data', 'disable')
        self.open_to_this_machine()
        self.shell('wm', 'dismiss-keyguard', check=False)
        size, density = self.shell('wm', 'size'), self.shell('wm', 'density')
        if f'{WIDTH}x{HEIGHT}' not in size or str(DENSITY) not in density:
            raise Failure(f'the screen is not {WIDTH}x{HEIGHT} at {DENSITY} dpi: {size}; {density}')

    def open_to_this_machine(self):
        """Puts the guest on its network, behind a firewall that lets only
        this machine be reached."""
        self.adb('root')
        self.adb('wait-for-device')
        for rule in FIREWALL:
            self.shell(*rule.split())
        # Back to the shell's user: Android passes no file's read grant on from
        # root, which a share's steps give.
        self.adb('unroot')
        until('adb as the shell again', lambda: self.shell('id', '-u', check=False) == '2000', 60, 1)
        # Mobile data, not Wi-Fi: the emulator's access point goes quiet some
        # minutes in, and doesn't come back.
        def on_network():
            # Asked each time: the phone service drops a request it isn't ready for.
            self.shell('svc', 'data', 'enable', check=False)
            return ' dev eth0 ' in self.shell('ip', 'route', 'get', HOST, check=False)

        until('the guest on its network', on_network, 60, 2)

    def measure(self):
        while self.emulator and self.emulator.poll() is None:
            self.peak_mib = max(self.peak_mib, group_mib(self.emulator.pid))
            time.sleep(1)

    def start_fake(self):
        port = free_port()
        self.fake_url = f'http://127.0.0.1:{port}'
        self.fake = subprocess.Popen(['bun', str(ROOT / 'testing/fake_discord.ts'), '--port', str(port),
                                      '--voice-address', HOST],
                                     stdout=(self.out / 'fake.log').open('wb'), stderr=subprocess.STDOUT,
                                     start_new_session=True)

        def healthy():
            if self.fake.poll() is not None:
                raise Failure(f'the fake Discord did not start; see {self.out / "fake.log"}')
            with contextlib.suppress(OSError):
                urllib.request.urlopen(f'{self.fake_url}/_control/health', timeout=1)
                return True

        until('the fake Discord', healthy, 30)
        # The same port on both sides: the fake's own addresses name it.
        self.link('reverse', f'tcp:{port}', f'tcp:{port}')

    def install(self, apk):
        self.adb('install', '-r', str(apk), timeout=600)
        self.shell('pm', 'clear', PACKAGE)
        # Signing in asks for notifications, in a dialog of Android's that would cover the app.
        self.shell('pm', 'grant', PACKAGE, 'android.permission.POST_NOTIFICATIONS')
        self.adb('logcat', '-c', check=False)
        self.follow_log('wb')

    def launch(self, **extras):
        """Starts the app with each of `extras` as a string extra."""
        arguments = [part for name, value in extras.items() for part in ('--es', name, value)]
        self.shell('am', 'start', '-W', '-n', ACTIVITY, *arguments)

    def start_app(self, **extras):
        """Starts the app against the fake, signed out, with its inspect socket open
        and `extras` besides."""
        # An emulator has software video decoders only.
        self.launch(ICEBREAK_DISCORD_TEST_SERVER=self.fake_url, ICEBREAK_DISCORD_TEST_UNLINKED='1',
                    ICEBREAK_ANDROID_SOFTWARE_VIDEO='1',
                    # The test APK keeps these, so that a process a
                    # notification starts is the fake's and can be read too.
                    RUNE_INSPECT_SOCKET=f'localabstract:{INSPECT}',
                    **{'dev.rune.INSPECT_SOCKET': f'localabstract:{INSPECT}'}, **extras)
        answer = self.adb('forward', 'tcp:0', f'localabstract:{INSPECT}')
        self.inspect_port = int(answer.decode().strip())
        self.links = [link for link in self.links if link[0] != 'forward']
        self.links.append(('forward', f'tcp:{self.inspect_port}', f'localabstract:{INSPECT}'))

    def app_pid(self):
        return self.shell('pidof', PACKAGE, check=False)

    def swipe_from_recents(self):
        """The app in front swiped away from the recent apps."""
        self.key(187)  # KEYCODE_APP_SWITCH
        time.sleep(3)
        self.shot('recent-apps')
        # A busy emulator can take a swipe for a short drag, and the card
        # springs back.
        for _ in range(4):
            self.shell('input', 'swipe', '540', '1200', '540', '100', '150')
            for _ in range(5):
                time.sleep(1)
                if not self.in_recents():
                    return
            print('the card is still in the recent apps; swiping again', flush=True)
        raise Failure('the app could not be swiped away from the recent apps')

    def in_recents(self):
        listed = self.shell('dumpsys', 'activity', 'recents')
        return any('Recent #' in line and PACKAGE in line for line in listed.splitlines())

    def service(self, name):
        """What the system holds of the app's service called `name`; empty
        while it isn't running."""
        listed = self.shell('dumpsys', 'activity', 'services', PACKAGE)
        return next((record for record in listed.split('* ServiceRecord{')[1:]
                     if f'/{name}' in record.partition('\n')[0]
                     or f'/dev.icebreak.{name}' in record.partition('\n')[0]), '')

    def call(self, method, params=None):
        """One request to Rune's inspect socket; none while it isn't listening."""
        request = {'jsonrpc': '2.0', 'id': 1, 'method': method, 'params': params or {}}
        try:
            with socket.create_connection(('127.0.0.1', self.inspect_port), timeout=20) as stream:
                stream.sendall(json.dumps(request).encode() + b'\n')
                for line in stream.makefile('rb'):
                    reply = json.loads(line)
                    if reply.get('id') == 1:
                        if 'error' in reply:
                            raise Failure(f'inspect {method}: {reply["error"]}')
                        return reply['result']
        except ConnectionRefusedError:
            # adb itself listens on the port, whether the app runs or not.
            self.relink()
        except (OSError, ValueError):
            return None
        return None

    def elements(self):
        tree = self.call('tree')
        return tree['tree']['elements'] if tree else []

    def find(self, match):
        """The first element on screen that `match`, a key or a function, takes."""
        if isinstance(match, str):
            key = match
            match = lambda element: element.get('key') == key
        return next((element for element in self.elements() if match(element)), None)

    def wait(self, what, match, seconds=60):
        """The element, once it holds still: a list still loading moves its rows
        from under a tap."""
        last = None

        def still():
            nonlocal last
            if not self.app_pid():
                raise Failure(f'{what}: the app is no longer running; see {self.out / "logcat.txt"}')
            element = self.find(match)
            rect = element and element['rect']
            held, last = rect == last, rect
            return element if held else None

        return until(what, still, seconds, 1)

    def gone(self, what, match, seconds=20):
        until(what, lambda: self.elements() and not self.find(match), seconds, 1)

    def tap(self, element):
        # A busy machine stalls Android's own parts: its "isn't responding" dialog,
        # which `hide_error_dialogs` does not always stop, would take the tap.
        self.shell('am', 'broadcast', '-a', 'android.intent.action.CLOSE_SYSTEM_DIALOGS', check=False)
        x, y, width, height = element['rect']
        self.shell('input', 'tap', str(round((x + width / 2) * SCALE)), str(round((y + height / 2) * SCALE)))

    def tap_until(self, element, what, done):
        """Taps what `element` finds until `done` answers, a few times over: a
        stalled emulator loses taps."""
        for left in reversed(range(3)):
            self.tap(element())
            try:
                return until(what, done, 20, 1)
            except Failure:
                if not left:
                    raise

    def bottom(self, element):
        """Where the element ends, in the screen's pixels."""
        return (element['rect'][1] + element['rect'][3]) * SCALE

    def scroll_to(self, what, match, seconds=60, above=.66):
        """Swipes up until the element rests wholly in the screen's upper `above`, and taps nothing."""
        def shown():
            element = self.find(match)
            if element and element['rect'] and self.bottom(element) < HEIGHT * above:
                time.sleep(.3)  # A list glides on after a swipe, and a tap would miss.
                return element if (self.find(match) or {}).get('rect') == element['rect'] else None
            self.shell('input', 'swipe', str(WIDTH // 2), str(HEIGHT * 3 // 5), str(WIDTH // 2),
                       str(HEIGHT // 5), '400', check=False)  # Refused while the software GPU stalls.

        return until(what, shown, seconds, 1.5)

    def type_text(self, text):
        # `input text` takes %s for a space, and its argument goes through the device's shell.
        self.shell('input', 'text', "'" + text.replace(' ', '%s') + "'")

    def tap_keys(self, words):
        """Types lowercase letters, spaces and Returns on the on-screen
        keyboard, which capitalises what it starts a sentence with."""
        keys = {' ': SPACE_BAR, '\n': RETURN_KEY}
        for letters, left, y in KEY_ROWS:
            keys.update((letter, (left + at * KEY_PITCH, y)) for at, letter in enumerate(letters))
        self.shell(';'.join(f'input tap {keys[letter][0]} {keys[letter][1]}' for letter in words))

    def key(self, code):
        self.shell('input', 'keyevent', str(code))

    def chord(self, *codes):
        """A hardware keyboard's keys held together."""
        self.shell('input', 'keycombination', *map(str, codes))

    def keyboard_shown(self):
        return 'mInputShown=true' in self.shell('dumpsys', 'input_method', check=False)

    def keyboard_top(self):
        """Where the on-screen keyboard starts, in the screen's pixels, as
        Android tells the windows under it; none while it is away."""
        state = self.shell('dumpsys', 'window')
        frames = re.findall(r'InsetsSource [^\n]*type=(?:ITYPE_)?ime\b[^\n]*?frame=\[\d+,(\d+)\]'
                            r'[^\n]*?visible=true', state, re.IGNORECASE)
        return min(map(int, frames), default=None)

    def dark_bar_icons(self):
        """Whether Android draws the status and navigation bars' icons dark
        over the app."""
        package = ACTIVITY.split('/')[0]
        windows = self.shell('dumpsys', 'window', 'windows').split('Window #')
        ours = ''.join(window for window in windows if f'package={package}' in window)
        return 'LIGHT_STATUS_BARS' in ours and 'LIGHT_NAVIGATION_BARS' in ours

    def fake_post(self, path):
        request = urllib.request.Request(f'{self.fake_url}{path}', method='POST')
        urllib.request.urlopen(request, timeout=10).close()

    def fake_get(self, path):
        with urllib.request.urlopen(f'{self.fake_url}{path}', timeout=10) as answer:
            return json.load(answer)

    def system_find(self, *words, part=False):
        """Where on Android's own screen (a prompt, the notification shade)
        something says one of `words`, in any case, or with `part` holds one
        of them; none while nothing does."""
        self.shell('uiautomator', 'dump', '/sdcard/window.xml', check=False)
        tree = self.shell('cat', '/sdcard/window.xml', check=False)
        wanted = {word.lower() for word in words}
        for node in re.findall(r'<node [^>]*>', tree):
            said = re.findall(r' (?:text|content-desc)="([^"]*)"', node)
            bounds = re.search(r' bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', node)
            said = [html.unescape(word).lower() for word in said]
            if bounds and any(want == word or part and want in word for want in wanted for word in said):
                left, top, right, bottom = map(int, bounds.groups())
                return (left + right) // 2, (top + bottom) // 2
        return None

    def system_tap(self, what, *words, seconds=40):
        at = until(what, lambda: self.system_find(*words), seconds, 1)
        self.shell('input', 'tap', *map(str, at))

    def hang_up_button(self):
        """Where the call notification's red Hang up is, in pixels, found by
        its colour: `uiautomator` never sees a shade with a call's ticking
        clock as idle, so it can't be asked."""
        raw = self.adb('exec-out', 'screencap')
        if len(raw) < 16:
            return None
        width, height = struct.unpack_from('<II', raw)
        # A screen still waking gives less than a whole picture.
        if len(raw) < 16 + width * height * 4:
            return None
        pixels = raw[len(raw) - width * height * 4:]
        columns, rows = [], []
        for y in range(0, height, 4):
            line = pixels[y * width * 4:(y + 1) * width * 4]
            red = [x for x in range(0, width // 2, 4)
                   if line[x * 4] > 180 and line[x * 4 + 1] < 80 and line[x * 4 + 2] < 80]
            # Wider than any badge or icon.
            if len(red) * 4 > width // 5:
                columns += red
                rows.append(y)
        return ((min(columns) + max(columns)) // 2, (min(rows) + max(rows)) // 2) if rows else None

    def shot(self, name, settle=1.5):
        """A screenshot, after what's moving has had `settle` seconds."""
        time.sleep(settle)
        path = self.out / f'{len(self.shots) + 1:02}-{name}.png'
        path.write_bytes(self.adb('exec-out', 'screencap', '-p'))
        self.shots.append(path)
        return path

    def close(self):
        self.end_log()
        if self.emulator and self.emulator.poll() is None:
            with contextlib.suppress(Failure, subprocess.TimeoutExpired):
                self.adb('emu', 'kill', check=False, timeout=30)
            with contextlib.suppress(subprocess.TimeoutExpired):
                self.emulator.wait(30)
            stop(self.emulator)
        stop(self.fake)
