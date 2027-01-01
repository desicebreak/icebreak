"""The plugin steps of testing/android_session.py: a plugin found by its git
address, read before it installs, turned on and answering a command, with its
helper confined; then again in a process that starts after the last was killed,
which on a phone is no crash to ask about.
"""
import shutil
import subprocess
import time

import git_https
from android_device import ACTIVITY, KEY_BACK, PACKAGE, ROOT, Failure, until
from android_share import test_extras

PLUGIN = 'com.example.ping'
FILES = f'/data/data/{PACKAGE}/files'
HELPER = 'libicebreak_plugins.so'
# Where the emulator keeps what `trust` needs.
CERTIFICATES = '/data/local/tmp/icebreak-authority'


def repository(device):
    """The folder of a repository that holds plugins/ping, as `me/plugins`."""
    folder = device.out / 'plugin-source'
    shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(ROOT / 'plugins/ping', folder / 'work/plugins/ping')
    git = ['git', '-C', str(folder / 'work'), '-c', 'user.name=test', '-c', 'user.email=test@example.com',
           '-c', 'commit.gpgsign=false']
    for arguments in (['init', '-q', '-b', 'main'], ['add', '.'], ['commit', '-q', '-m', 'plugins'],
                      ['clone', '-q', '--bare', '.', str(folder / 'me/plugins.git')]):
        subprocess.run([*git, *arguments], check=True)
    return folder


def trust(device, authority):
    """Adds `authority` to those Android trusts, as the running app sees them:
    each app has a view of the files of its own, and the store is read-only."""
    script = device.out / 'trust.sh'
    script.write_text(f"""set -e
mkdir -p {CERTIFICATES}.kept
cp /apex/com.android.conscrypt/cacerts/* {CERTIFICATES}.pem {CERTIFICATES}.kept/
mount -t tmpfs tmpfs /apex/com.android.conscrypt/cacerts
cp {CERTIFICATES}.kept/* /apex/com.android.conscrypt/cacerts/
chmod 755 /apex/com.android.conscrypt/cacerts
chmod 644 /apex/com.android.conscrypt/cacerts/*
chcon -R u:object_r:system_security_cacerts_file:s0 /apex/com.android.conscrypt/cacerts
""")
    device.adb('push', str(authority), f'{CERTIFICATES}.pem')
    device.adb('push', str(script), f'{CERTIFICATES}.sh')
    device.shell('su', '0', 'nsenter', '-t', device.app_pid(), '-m', 'sh', f'{CERTIFICATES}.sh')


def find(device, address):
    device.tap(device.wait('the address field', 'settings/plugins/address'))
    until('the keyboard over the address field', device.keyboard_shown, 30, 1)
    device.type_text(address)
    device.tap(device.wait('Find plugin', 'settings/plugins/find'))


def install(device, address, authority):
    device.tap(device.wait('the way into Settings', 'account/settings'))
    device.tap(device.scroll_to('the Plugins section', 'settings/nav/plugins', above=.9))
    find(device, address)
    # Android trusts no such authority yet, so nothing is read from it.
    device.wait('the certificate being refused', lambda element: element.get('key') == 'settings/plugins/find-state'
                and 'certificate' in (element.get('text') or element.get('label') or ''))
    trust(device, authority)
    device.tap(device.wait('Find plugin', 'settings/plugins/find'))
    device.wait('the plugin\'s review', 'plugin-review/install')
    if device.find(f'settings/plugins/row/{PLUGIN}'):
        raise Failure('the plugin was installed before its review was answered')
    device.shot('plugin-review')
    device.tap(device.wait('Install', 'plugin-review/install'))
    device.tap(device.wait('the plugin\'s switch', f'settings/plugins/toggle/{PLUGIN}'))
    until('the plugin running', lambda: helper(device), 30, 1)
    device.shot('plugin-on', settle=3)
    for _ in range(2):
        device.key(KEY_BACK)
        time.sleep(2)
    device.gone('Settings closing', 'settings/plugins/address')


def helper(device):
    """The helper's process, once it runs."""
    return device.shell('pidof', HELPER, check=False)


def confined(device, report):
    """The helper opens no socket and starts no program, whatever else this
    Android lets an app keep from itself."""
    folder = device.shell('pm', 'path', PACKAGE).split(':')[1].rsplit('/', 1)[0]
    program = f'{folder}/lib/x86_64/{HELPER}'
    said = device.shell('run-as', PACKAGE, program, 'sandbox-check', f'{FILES}/plugins/store',
                        f'{FILES}/plugins/cache/appcontainer', FILES)
    report['plugin_sandbox'] = said.splitlines()
    for wall in ('read_store=true', 'socket=false', 'exec=false', 'thread=true'):
        if wall not in said.splitlines():
            raise Failure(f'the plugin helper\'s sandbox has no {wall}:\n{said}')


def answers(device, session, name):
    """`/ping` answers in the conversation, and isn't sent as a message."""
    session.open_server(device)
    session.focus_composer(device)
    device.type_text('/ping')
    session.composed(device, '/ping')
    device.tap(device.wait('the send button', 'composer/send'))
    device.wait('the plugin\'s answer', lambda element: element.get('text') == 'pong')
    if session.fake_holds(device, '/ping'):
        raise Failure('/ping was sent to the server as a message')
    device.shot(name, settle=2)


def walk(device, session, report):
    """From the list of servers, and back to it."""
    folder = repository(device)
    with git_https.serve(folder, folder) as (port, authority):
        device.link('reverse', f'tcp:{port}', f'tcp:{port}')
        install(device, f'https://{git_https.ADDRESS}:{port}/me/plugins#path=plugins/ping', authority)
    confined(device, report)
    answers(device, session, 'plugin-answers')
    rss = device.shell('ps', '-o', 'RSS=', '-p', helper(device), check=False)
    report['plugin_helper_mib'] = round(int(rss or 0) / 1024, 1)
    # Android ends an app whenever it needs the room.
    device.shell('am', 'force-stop', PACKAGE)
    until('the helper ending with the app', lambda: not helper(device), 20, 1)
    device.shell('am', 'start', '-W', '-n', ACTIVITY, *test_extras(device))
    device.wait('the servers after the app was killed', 'rail/list', 90)
    if device.find('plugin-crash'):
        raise Failure('an app Android killed is asked about as if a plugin had crashed it')
    answers(device, session, 'plugin-answers-again')
    device.tap(device.wait('the way back', 'mobile/back'))
