<!-- keep-yapfast-file: this page is about the old name, so the rename script leaves it alone -->
# Installs from before the rename

Icebreak was called Yapfast before the project was renamed. Someone who updates
or reinstalls keeps what they had, and the old name still works where something
outside Icebreak may name it. This page lists each such place, where its code
is, and how to take it out. The code is in modules and files of its own, each
starting with a comment that says so, so that deleting the compatibility is
deleting those files and the calls to them.

| What | How it carries over | Code |
| --- | --- | --- |
| Data folder (settings, caches, logins file, plugins) | The first start moves the old folder to the new name when the new one isn't there. If it can't move it, it uses the old folder where it is. `--data-dir` is never touched. | `crates/icebreak-core/src/legacy/directory.rs`, called by `default_directory` |
| Environment variables | Each `YAPFAST_NAME` that is set, with no `ICEBREAK_NAME`, is copied to `ICEBREAK_NAME` at the start of `main`. | `crates/icebreak-core/src/legacy/environment.rs` |
| Discord logins in the OS credential store | Under the new service name first, then the old one; a login found there is written under the new name and removed from the old. The account list, each account's login, and the cache key all go this way. | `crates/icebreak-discord-proto/src/legacy.rs`, `crates/icebreak-discord-api/src/token/carried.rs` |
| Matrix logins (`matrix` build) | Moved the same way when the session loads. | `crates/icebreak-core/src/legacy/matrix_keyring.rs` |
| Links | `yapfast:` links parse as `icebreak:` ones, and are taken from the command line. The Linux desktop entry and the Windows installer register both schemes. | `crates/icebreak-discord-proto/src/legacy.rs`, `crates/icebreak-core/src/legacy/mod.rs`, `packaging/` |
| Start at sign-in | An entry the old name made (an XDG autostart file, the Run key's value) shows in Settings as it was, and is replaced by Icebreak's own at the next start; turning the setting off removes both. Linux only: the Run key's value on Windows isn't carried over yet. | `crates/icebreak-rune/src/legacy.rs`, `crates/icebreak-rune/src/autostart.rs` |
| The AppImage's menu entry | An entry and icon the old AppImage wrote that run this AppImage are removed before Icebreak writes its own, so the menu doesn't show it twice. | `src/legacy.rs`, `src/desktop_entry.rs` |
| `discord:` links claimed in Settings | A default that still names the old desktop entry is moved to Icebreak's at the start (Linux). Windows: the old note of who had the links before, and the old `yapfast:` command, aren't carried over yet, as Rune keeps its own note of the previous handlers (`url-scheme-previous`). | `crates/icebreak-rune/src/legacy.rs` |
| Plugins | A folder, an index or a repository whose manifest has the old file name (`yapfast-plugin.json`) is read as `icebreak-plugin.toml`, and a manifest in that old JSON form is parsed as JSON (a text that starts with `{`); the manifest key `min_yapfast` is read as `min_icebreak`; a plugin may not take the old name any more than the new. | `crates/icebreak-plugin-api/src/legacy.rs` (`is_json`, with the callers in `manifest.rs` and `crates/icebreak-plugins/src/lib.rs`), `crates/icebreak-plugin-host/src/fetch/legacy.rs` |
| Themes | A theme file of format `yapfast-theme` imports, and a `theme.json` key `min_yapfast` is read as `min_icebreak`; text in the old JSON form (it starts with `{`) is parsed as JSON where TOML is expected. A folder is still found by `theme.toml` only. | `crates/icebreak-core/src/legacy/mod.rs` (`is_json`) |
| Windows installer | The AppId is the one the old installer had, so setup replaces that install in place, in its own folder, and removes `yapfast.exe`, `yapfast-plugins.exe`, the old shortcuts, the old Run value and notification registration. | `packaging/windows/icebreak.iss` |
| Arch package | `replaces` and `conflicts` name the old package. | `packaging/arch/PKGBUILD` |
| Release signatures | See below. | `src/update/legacy.rs` |
| AppImage update files | See below. | `scripts/package-linux.py` |

Those files and calls are all that `grep -rl keep-yapfast` finds, besides this
page. The rename script (`rename-to-icebreak`, which moved the project from one
name to the other) leaves anything marked `keep-yapfast` as it is.

## What an old install does when it looks for the next release

An install of Yapfast asks GitHub's API for
`repos/yapfast/yapfast/releases`. GitHub answers a renamed or moved repository
with a redirect to the new one, which the updater follows, so it finds the new
releases, as long as no one makes a new repository at the old name. It then:

- **Picks the release's file by the end of its name** (`-x86_64.AppImage`,
  `-windows-x64-setup.exe`), not by its start, so `Icebreak-0.6.0-x86_64.AppImage`
  is found.
- **Reads the sums by the file's name**, which `SHA256SUMS.txt` lists as
  published, and **checks the signature's trusted comment**, which an old
  install requires to be `yapfast TAG SHA256SUMS.txt`. A release signed with
  `icebreak TAG SHA256SUMS.txt` is refused there as "for another release". So
  `scripts/sign-release`, which signs the stable releases, signs with the old
  comment, and this Icebreak takes either (`src/update/legacy.rs`). Nightlies
  are unsigned, so the old comment doesn't apply to them.
- **An AppImage** is replaced in place, under its own name, and starts again from
  there. **A Windows installer** is run silently, over the old install, and the
  old Yapfast then tries to start `yapfast.exe`, which the installer has just
  removed: the update is done, but the program doesn't reopen by itself. It
  starts from the Start menu, or at the next sign-in if that was on.
- **AppImageUpdate and managers such as Gear Lever** look for
  `Yapfast-*-ARCH.AppImage.zsync` in the latest release. Each build also writes a
  copy of its `.zsync` file under that name for them.

When the releases have gone out for long enough, sign with the new comment, stop
writing the `.zsync` copy, and delete the modules above. What to do outside the
repository is in the pull request that renamed the project.

## Branches from before the rename

A branch that still says Yapfast brings itself over by running
`scripts/rename-to-icebreak` before it merges main. The script is on main only,
so take a copy and run that, from the branch's root with a clean tree:

```sh
git fetch origin
git show origin/main:scripts/rename-to-icebreak > /tmp/rename-to-icebreak
chmod +x /tmp/rename-to-icebreak
nix develop path:./nix --command /tmp/rename-to-icebreak --commit
git merge origin/main
```

It makes one commit, `refactor: rename Yapfast to Icebreak`, which holds its own
invocation. Run it again after more work on the branch: it is idempotent, and
changes only what still says Yapfast. Merging main then has the same files on both
sides, with only the branch's own changes to settle. `--dry-run` lists what it
would change. What it keeps under the old name, and why, is in
`scripts/rename-to-icebreak --doc`, and the compatibility code on this
page is protected from it by `keep-yapfast` markers.
