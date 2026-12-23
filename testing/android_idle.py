"""What the background connection costs on the emulator, against
testing/fake_discord.ts: the app's private memory in front, at Home and swiped
away, and over an idle stretch with the screen off its processor time, how
often its threads woke and what crossed the loopback its connection uses.

    nix develop path:./nix#android-emulator --command \\
        python3 testing/android_idle.py --apk dist/android/....apk

The emulator says what the app does, not what a phone's battery loses by it.
"""
import argparse
import json
import re
import signal
import sys
import time
from pathlib import Path

from android_device import KEY_HOME, KEY_SLEEP, PACKAGE, ROOT, Device, until
from android_session import open_server, sign_in

# What the app trims on going out of sight, it has trimmed by then.
TRIMMED_S = 60


def private_kib(device):
    """The app's private memory, as `dumpsys meminfo` totals it."""
    listed = device.shell('dumpsys', 'meminfo', device.app_pid())
    total = re.search(r'^ +TOTAL +(\d+) +(\d+) +(\d+)', listed, re.M)
    return int(total[2]) + int(total[3])


def counters(device):
    """What the app's process has used so far, and the loopback carried."""
    pid = device.app_pid()
    # The fields after the name, which may hold spaces; utime is the 14th.
    fields = device.shell('cat', f'/proc/{pid}/stat').rpartition(') ')[2].split()
    ticks = int(device.shell('getconf', 'CLK_TCK'))
    status = device.shell(f'cat /proc/{pid}/task/*/status', check=False)
    interfaces = device.shell('cat', '/proc/net/dev')
    loopback = re.search(r'^ *lo: *(\d+) +(\d+)', interfaces, re.M)
    return {
        'pid': int(pid),
        'cpu_s': (int(fields[11]) + int(fields[12])) / ticks,
        'wakeups': sum(map(int, re.findall(r'^voluntary_ctxt_switches:\s+(\d+)', status, re.M))),
        'loopback_bytes': int(loopback[1]),
        'loopback_packets': int(loopback[2]),
    }


def measure(device, minutes, report):
    open_server(device)
    time.sleep(10)
    report['private_kib_in_front'] = private_kib(device)
    device.key(KEY_HOME)
    time.sleep(1)
    report['private_kib_at_home_after_1_s'] = private_kib(device)
    time.sleep(TRIMMED_S)
    report[f'private_kib_at_home_after_{TRIMMED_S}_s'] = private_kib(device)
    device.key(KEY_SLEEP)
    device.shell('dumpsys', 'battery', 'unplug')
    device.shell('dumpsys', 'batterystats', '--reset')
    time.sleep(30)
    before = counters(device)
    time.sleep(minutes * 60)
    after = counters(device)
    assert after['pid'] == before['pid'], 'the app was restarted while idle'
    report['idle_minutes'] = minutes
    report['idle'] = {name: round(after[name] - before[name], 2) for name in before if name != 'pid'}
    stats = device.shell('dumpsys', 'batterystats', PACKAGE)
    (device.out / 'batterystats.txt').write_text(stats)
    device.shell('dumpsys', 'battery', 'reset')


def swipe_away(device, report):
    device.shell('input', 'keyevent', '224')
    device.shell('wm', 'dismiss-keyguard')
    device.launch()
    device.wait('the conversation again', 'composer', 90)
    device.key(187)  # KEYCODE_APP_SWITCH
    time.sleep(3)
    device.shell('input', 'swipe', '540', '1200', '540', '100', '150')
    time.sleep(TRIMMED_S)
    until('the process kept', device.app_pid, 5)
    report[f'private_kib_swiped_away_after_{TRIMMED_S}_s'] = private_kib(device)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apk', type=Path, required=True, help='a scripts/build-android --test x86_64 APK')
    parser.add_argument('--minutes', type=float, default=10)
    parser.add_argument('--out', type=Path, default=ROOT / 'target/android-idle')
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    report = {'apk': str(args.apk)}
    with Device(args.out.resolve()) as device:
        device.start_fake()
        device.install(args.apk.resolve())
        device.start_app()
        sign_in(device)
        measure(device, args.minutes, report)
        swipe_away(device, report)
    (args.out / 'report.json').write_text(json.dumps(report, indent=1) + '\n')
    print(json.dumps(report, indent=1))


if __name__ == '__main__':
    main()
