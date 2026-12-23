"""Installs a release APK on the test emulator as a phone would get it, and measures it.

It installs `--older`, installs `--apk` over it, checks that the older one and
any `--foreign` APK (another key's) are then refused, screenshots the launcher
icon plain and themed, and measures what each APK takes on disk and how long a
cold start of it takes, with the file cache dropped. `--compare` adds APKs to
measure beside `--apk`. The APKs need one key for the update to go through, so
build both with the same one (docs/packaging.md, Android and iOS).

It takes testing/android_session.py's emulator, and writes screenshots and
`install.json` to `--out`.
"""
import argparse
import json
import os
import re
import signal
import statistics
import subprocess
import sys
import time
from pathlib import Path

from android_device import ACTIVITY, KEY_HOME, PACKAGE, ROOT, SERIAL, Device, Failure, until

KEY_ALL_APPS = 284


def install(device, apk, *flags):
    """What `adb install` answers: `Success`, or why it was refused."""
    done = subprocess.run(['adb', '-s', SERIAL, 'install', *flags, str(apk)],
                          capture_output=True, env=device.env, timeout=600)
    said = (done.stdout + done.stderr).decode(errors='replace')
    refused = re.search(r'INSTALL_\w+', said)
    if refused:
        return refused[0]
    if done.returncode or 'Success' not in said:
        raise Failure(f'adb install {apk.name}: {said.strip()}')
    return 'Success'


def must(what, answer, wanted):
    if answer != wanted:
        raise Failure(f'{what}: {answer}, not {wanted}')
    return answer


def package(device):
    dump = device.shell('dumpsys', 'package', PACKAGE)

    def field(pattern):
        found = re.search(pattern, dump)
        return found[1] if found else None

    return {'version_code': int(field(r'versionCode=(\d+)') or 0),
            'version_name': field(r'versionName=(\S+)'),
            'first_installed': field(r'firstInstallTime=([^\n]+)')}


def start(device):
    """Starts the app; the milliseconds to its first frame."""
    said = device.shell('am', 'start', '-W', '-n', ACTIVITY)
    took = re.search(r'TotalTime: (\d+)', said)
    if not took:
        raise Failure(f'the app did not start: {said}')
    return int(took[1])


def on_disk(device):
    """What the installed package takes, in KiB, and its files' bytes."""
    folder = device.shell('pm', 'path', PACKAGE).split(':', 1)[1].rsplit('/', 1)[0]
    listed = device.shell(f"find {folder} -type f -exec stat -c '%s %n' {{}} +")
    files = {name.removeprefix(f'{folder}/'): int(size)
             for size, name in (line.split(' ', 1) for line in listed.splitlines())}
    return {'kib': int(device.shell(f'du -sk {folder}').split()[0]), 'files': files}


def cold_starts(device, runs):
    times = []
    for _ in range(runs):
        device.shell('am', 'force-stop', PACKAGE)
        time.sleep(2)
        # So that the library is read from storage, as after a restart.
        device.shell('sync; echo 3 > /proc/sys/vm/drop_caches')
        time.sleep(1)
        times.append(start(device))
        time.sleep(3)
    return times


def update(device, args, report):
    must('installing the older APK', install(device, args.older), 'Success')
    report['older'] = package(device)
    start(device)
    device.shot('older-started', settle=8)
    must('updating over it', install(device, args.apk, '-r'), 'Success')
    report['newer'] = package(device)
    if report['newer']['version_code'] <= report['older']['version_code']:
        raise Failure('the version code did not rise')
    if report['newer']['first_installed'] != report['older']['first_installed']:
        raise Failure('the update installed the app anew')
    start(device)
    device.shot('updated-started', settle=8)
    report['older_over_newer'] = must('installing the older one over it', install(device, args.older, '-r'),
                                      'INSTALL_FAILED_VERSION_DOWNGRADE')
    if args.foreign:
        report['other_key'] = must('installing another key\'s APK', install(device, args.foreign, '-r'),
                                   'INSTALL_FAILED_UPDATE_INCOMPATIBLE')


def icons(device, report):
    """The app drawer, then the icon on the home screen, plain and themed."""
    device.shell('am', 'force-stop', PACKAGE)
    device.key(KEY_HOME)

    def drawer():
        # The All Apps key, and a swipe up for a launcher that ignores it.
        device.key(KEY_ALL_APPS)
        time.sleep(2)
        at = device.system_find('Icebreak')
        if not at:
            device.shell('input', 'swipe', '540', '1600', '540', '200', '400')
            time.sleep(2)
            at = device.system_find('Icebreak')
        return at

    at = until('Icebreak in the app drawer', drawer, 60)
    device.shot('app-drawer', settle=2)
    device.shell('input', 'draganddrop', *map(str, at), '540', '1200', '1500')
    device.key(KEY_HOME)
    device.shot('home-screen', settle=4)
    # The launcher's own setting; a launcher without it keeps the plain icon.
    report['themed'] = device.shell('content', 'update', '--uri',
                                    'content://com.android.launcher3.grid_control/set_icon_themed',
                                    '--bind', 'boolean_value:b:true', check=False)
    device.shot('home-screen-themed', settle=6)


def measure(device, args, report):
    apks = {'apk': args.apk, **dict(one.split('=', 1) for one in args.compare)}
    sizes = report['measured'] = {label: {'bytes': Path(apk).stat().st_size, 'cold_ms': []}
                                  for label, apk in apks.items()}
    # Twice round, so that one busy spell of the host doesn't fall on one APK.
    for _ in range(2):
        for label, apk in apks.items():
            device.adb('uninstall', PACKAGE, check=False)
            must(f'installing {label}', install(device, Path(apk).resolve()), 'Success')
            sizes[label].setdefault('installed', on_disk(device))
            # The first start after an install is slower, and left out.
            start(device)
            time.sleep(5)
            sizes[label]['cold_ms'] += cold_starts(device, args.runs)
            sizes[label].setdefault('host_load', []).append(os.getloadavg()[0])
    for one in sizes.values():
        one['cold_median_ms'] = statistics.median(one['cold_ms'])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--apk', type=Path, required=True, help='the newer release APK, x86_64')
    parser.add_argument('--older', type=Path, required=True, help='one with a lower version code and the same key')
    parser.add_argument('--foreign', type=Path, help='one signed with another key')
    parser.add_argument('--compare', action='append', default=[], metavar='LABEL=APK', help='also measure this one')
    parser.add_argument('--runs', type=int, default=8, help='cold starts of each APK in each of two rounds')
    parser.add_argument('--out', type=Path, default=ROOT / 'target/android-install')
    args = parser.parse_args()
    args.apk, args.older = args.apk.resolve(), args.older.resolve()
    args.foreign = args.foreign.resolve() if args.foreign else None
    # So that a cancelled run still stops the emulator.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    report = {}
    try:
        with Device(args.out.resolve()) as device:
            try:
                update(device, args, report)
                icons(device, report)
                # Root's, for the installed files and the file cache.
                device.adb('root')
                device.adb('wait-for-device')
                measure(device, args, report)
            finally:
                (args.out / 'install.json').write_text(json.dumps(report, indent=1) + '\n')
    except Failure as failure:
        raise SystemExit(f'android_install: {failure}') from None
    print(json.dumps(report, indent=1))


if __name__ == '__main__':
    main()
