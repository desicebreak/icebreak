# A keyring on Linux

Icebreak keeps your login in the desktop's keyring: any program that answers the
Secret Service D-Bus interface. GNOME, KDE Plasma and most other full desktops
start one for you. A window manager on its own, such as Hyprland, Sway or i3,
often has none, and then Icebreak says so when you link an account.

To set one up, install one of these and turn it on:

- **GNOME Keyring** (`gnome-keyring`): start
  `gnome-keyring-daemon --start --components=secrets` with your session.
- **KWallet** (KDE): turn on the wallet in System Settings.
- **KeePassXC**: Settings → Secret Service Integration → Enable, and choose the
  group programs may use. It answers while the database is unlocked.

On NixOS, `services.gnome.gnome-keyring.enable = true;` does the first.

To see whether one answers, run
`busctl --user status org.freedesktop.secrets`. A keyring that's locked asks for
its password the first time; the login manager can unlock it as you log in, if its
PAM module is set up.

Without one, **Keep it in a file** stores the login in a file only your user can
read, unencrypted ([sessions](sessions.md)).
