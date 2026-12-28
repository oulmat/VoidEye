# Linux: tray and start at login

Open **Signal Studio → System → Linux session**. “Start wallpaper at login” is off by default. Enabling it writes a single per-user XDG autostart entry at `$XDG_CONFIG_HOME/autostart/io.github.oulmat.VoidEye.desktop` (normally `~/.config/autostart/`). Disabling removes that exact entry. Existing different files or symlinks are not overwritten or removed. If you move the portable program, turn the option off before moving and on after; manually remove only your old entry if already moved. The stored absolute program/config paths must remain accessible at login. To support desktop launchers consistently, the executable path may not contain `%` or `=`; config directory names may contain both. There is no system service or privileged installation.

At login Signal Studio starts its normal guarded wallpaper child with the saved config. If the desktop does not support the wallpaper backend, the console remains visible and shows its normal diagnostic. Closing the console stops its own wallpaper and separate preview; no other processes are stopped. Use **Minimize settings** to leave it running. The app deliberately keeps its taskbar entry, so you aren't left without access if a panel disappears.

The optional system tray uses a StatusNotifierItem and DBusMenu. Click the eye icon to show settings, or open its menu to show settings, start/stop the wallpaper or quit. KDE Plasma has an SNI host; on GNOME a compatible indicator extension is needed; on Xfce enable a Status Notifier/Status Tray panel plugin. The tray uses the system `/usr/bin/python3` and GObject Introspection with Gio/GLib (Debian/Ubuntu: `python3-gi`); neither the wallpaper nor XDG autostart depends on Python. Nothing is installed automatically. Missing panel/watcher, session bus or Python binding leaves the normal app usable. Tray activation requests unminimize/focus; whether a Wayland compositor raises the window is up to it.

Targeted smoke test on Linux, using a fresh *private* bus, no real tray:
```sh
env -u DISPLAY -u WAYLAND_DISPLAY dbus-run-session -- /usr/bin/python3 port/tools/test_linux_sni.py
```
For a desktop acceptance test: start the normal app in Plasma or Xfce with a tray host, minimize/restore via the icon, toggle wallpaper twice, and quit. On a disposable user account enable login start, sign out/in and verify the wallpaper; disable it, sign out/in again and verify it does not start. Do not alter another user's login entries for testing.

[Status notifier item](https://specifications.freedesktop.org/status-notifier-item/latest-single/) · [XDG autostart](https://specifications.freedesktop.org/autostart/latest/) · [Desktop entry Exec format](https://specifications.freedesktop.org/desktop-entry/latest/exec-variables.html)
