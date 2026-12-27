# Linux: preview vs actual wallpaper
`--preview` is an ordinary window, with local pointer/click events. `--wallpaper` is not a fullscreen window pretending to be the desktop. It runs only in a native X11 session where VoidEye can prove it has a managed, click-through desktop layer. No root privileges or input-device access. No modifications to existing wallpaper files, desktop settings, icons, services or autostart.

- Window manager must advertise EWMH desktop/stacking/below/taskbar/pager/desktop hints and pass the reciprocal supporting-WM check. The window starts hidden. Before mapping: X Shape 1.1 empty INPUT region, desktop type, no activation/input focus, skip pager/taskbar, below, all workspaces. During mapping: the visual bounding region is empty while winit asks the WM to map the surface. After the WM manages it, resend the empty INPUT shape on the client (not its frame), verify actual stack below ordinary clients and input transparency including the outermost WM frame, and only then restore the visual bounds. Recheck periodically; stop if unsafe, without altering the WM. A window manager that adds an input-catching frame is **not supported**.
- A file manager or compositor that already owns a desktop window overlapping the chosen monitor is declined deliberately: covering its icons or killing its process is not a wallpaper implementation. GNOME Shell, KDE Plasma and other shells with owned desktop layers are **not claimed compatible**. Use preview for those sessions; don't remove your file manager. True shell integration is future work.
- Pointer coordinates are **physical X root pixels**, not logical pixels. The animation uses the monitor's origin/extent. Only the left button is sampled, no keyboard listener, global input hook, image capture or event injection. A press must start on uncovered desktop on that monitor; clicks on applications, settings, panels and icons are suppressed. Idle cursor tracking still works over applications. Very short clicks between animation frames can be missed; dedicated multi-screen X setups need hardware validation.
- **Wayland:** settings/preview use ordinary application windows. Wallpaper explicitly refuses Wayland and XWayland. Session-wide mouse position/buttons are not obtained. A future host would need a native compositor-specific backend (e.g. background layer-surface on compositors supporting layer-shell); `xdg_toplevel` is not a substitute. No claim that all Wayland desktops support layer-shell.
- **Dependencies:** a Vulkan driver, the normal runtime libraries for winit/egui, and an X11 server with SHAPE for wallpaper. Mesa lavapipe can exercise rendering without a physical GPU; CPU performance is not representative of a graphics card. Never use a remote unauthenticated X server.

Example from the repository root in an isolated graphical session:
```sh
cargo test --manifest-path port/core/Cargo.toml --locked
cargo build --manifest-path port/app/Cargo.toml --locked
BIN=port/app/target/debug/voideye-port   # override if CARGO_TARGET_DIR is set
QA="$(mktemp -d)"
"$BIN" --self-test --config-dir "$QA"
"$BIN" --preview --duration-ms 4000 --config-dir "$QA"
"$BIN" --wallpaper --duration-ms 4000 --config-dir "$QA"
```
An offscreen GPU readback, a preview, a validated desktop attach and a real compositor desk are four separate checks. Do not mark the last one passed based on any of the first three. For EWMH behavior, see [desktop features and stacking](https://specifications.freedesktop.org/wm/latest-single/); for Wayland, [layer-shell protocol](https://wayland.app/protocols/wlr-layer-shell-unstable-v1).
