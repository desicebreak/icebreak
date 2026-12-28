#!/usr/bin/env python3
"""The second Android run of scripts/test-android: Discord by password, Matrix and
Fluxer on a phone. Each gets the app fresh, signed out. Matrix needs the local homeserver of
`scripts/test-stack up` and is skipped, saying so, without it; Fluxer runs
against testing/fake_fluxer.ts, which this starts.
"""
import argparse
import json
import signal
import sys
import time
from pathlib import Path

import android_fluxer
import android_matrix
import android_password
from android_device import PACKAGE, ROOT, Device, Failure
from android_session import crashes


def fresh(device, apk):
    """The app as just installed, its log started over."""
    device.end_log()
    device.install(apk)
    device.start_app()


def run(apk, out, only):
    report = {'apk': str(apk)}
    started = time.monotonic()
    walks = {'password': android_password.walk, 'matrix': android_matrix.walk,
             'fluxer': android_fluxer.walk}
    if only:
        walks = {only: walks[only]}
    if 'matrix' in walks and not android_matrix.reachable():
        if only:
            raise Failure('the Matrix homeserver does not answer: scripts/test-stack up')
        del walks['matrix']
        report['matrix'] = 'skipped: no homeserver on 18008 (scripts/test-stack up)'
    with Device(out) as device:
        device.start_fake()
        for name, walk in walks.items():
            fresh(device, apk)
            try:
                walk(device, report)
                if crashes(device):
                    raise Failure('the log holds a crash:\n' + '\n'.join(crashes(device)[:10]))
            except Failure as failure:
                (out / f'{name}-failure-tree.json').write_text(json.dumps(device.elements(), indent=1))
                device.shot(f'{name}-failure', settle=0)
                raise Failure(f'{name}: {failure}') from None
            device.shell('am', 'force-stop', PACKAGE)
        report['screenshots'] = [str(path) for path in device.shots]
    report['took_s'] = round(time.monotonic() - started)
    (out / 'report.json').write_text(json.dumps(report, indent=1) + '\n')
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apk', type=Path, required=True, help='a scripts/build-android --test x86_64 APK')
    parser.add_argument('--out', type=Path, default=ROOT / 'target/android-test-networks')
    parser.add_argument('--only', choices=['password', 'matrix', 'fluxer'])
    args = parser.parse_args()
    # So that a cancelled run still stops the emulator.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    try:
        report = run(args.apk.resolve(), args.out.resolve(), args.only)
    except Failure as failure:
        raise SystemExit(f'test-android: {failure}')
    print(json.dumps(report, indent=1))


if __name__ == '__main__':
    main()
