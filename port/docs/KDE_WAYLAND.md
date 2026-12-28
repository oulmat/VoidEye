# KDE Plasma / Wayland (experimental, Linux only)

**Normal Plasma 6 desktop with icons and widgets.** The safe path is the optional **VoidEye wallpaper type**. It lives inside Plasma's own desktop containment, not in an always-on-top window. The application never changes the wallpaper type or your Plasma configuration for you.

1. For a source checkout, build the small Qt bridge against your distribution's Qt (Qt 6.5+ Core, Gui, Quick, Qml, Network development packages; CMake and a C++ compiler). Source is under `port/kde` (or `kde` in a portable package):
   ```sh
   cmake -S port/kde -B /tmp/voideye-plasma-build -DCMAKE_BUILD_TYPE=Release
   cmake --build /tmp/voideye-plasma-build --parallel 2
   cmake --install /tmp/voideye-plasma-build --prefix "$HOME/.local"
   ```
   This installs only `~/.local/share/plasma/wallpapers/io.github.oulmat.voideye`. No sudo, system service, KWin script or shell replacement.
2. On the **primary display**, right-click the desktop → **Configure Desktop and Wallpaper** → **Wallpaper type: VoidEye** → Apply. Open Signal Studio normally and choose **Start Wallpaper**.
3. **Stop Wallpaper** disconnects the renderer and leaves an idle dark background. To restore your previous wallpaper, choose the previous type in Plasma. Uninstall the module only after switching away, by removing that one user-installed package directory.

The Plasma bridge paints real rendered eye frames below Folder View and widgets. It passes the fullscreen state of the active task on the wallpaper monitor to the shared Gaming Mode and power policy. Only clicks/hover delivered to the wallpaper itself are sampled: no global cursor, screen capture, device reads or grabs. Some Plasma layouts may consume desktop clicks before the wallpaper; Preview always supports its own local input. V1 supports a single primary output; the shared socket caps transport to 768px longest edge / 360k pixels, 20fps or less. This is not a full-resolution, multi-monitor native Plasma compositor integration.

**Bare layer-shell.** On a compositor advertising `zwlr_layer_shell_v1`, with no other shell painting that same background layer, start with:
```sh
VOIDEYE_WLR_BACKGROUND=1 ./voideye-port --wallpaper
```
This path uses a real WGPU Wayland surface per selected monitor, BACKGROUND only, empty input region, no keyboard interactivity, anchored to all four edges. Animation advances on compositor frame callbacks (and obeys frame/energy caps). No seat/input or global cursor is requested. This bare protocol does not report foreground games: lock/battery limits still apply, and an obscured wallpaper follows the compositor's frame callbacks; explicit active-fullscreen detection belongs to the Plasma wallpaper type. A missing protocol or lost display stops the wallpaper; there is no XWayland/ordinary-window fallback. The settings/Preview window is unaffected. On normal Plasma an opaque layer-shell surface can hide or be hidden by the desktop; **do not use that opt-in in place of the wallpaper type**. The layer-shell protocol explicitly does not order peers within a layer; KWin places the BACKGROUND layer in its DesktopLayer.

**Reproducible isolated QA.** Run `port/tools/linux_wlr_smoke.py /absolute/path/to/voideye-port --isolated` with the environment of a disposable headless Sway instance, only `HEADLESS-*` outputs, swaymsg and grim installed, and a black background (no other wallpaper). The harness checks real colored pixels on a virtual output plus role, input passthrough policy, frame callback and shutdown when the parent closes. It refuses to screenshot a normal desktop. This is a layer-shell test, not a substitute for checking KWin, Folder View, lock, Overview, hotplug and icon clicks on a real Plasma desktop.

**Verified on isolated systems.** With a physical-machine-backed Debian VM, native Sway layer-shell changed an empty 640×480 headless output to 40,515 strongly red eye pixels; two frames were presented, input remained passive, and closing the controller stopped the process. Separately, a diskless, networkless cloud QEMU guest ran the compiled Qt 6.8.2 wallpaper bridge and the normal Rust wallpaper entry point against llvmpipe/Vulkan. Two authored 384×384 frames reached the Qt Quick scene graph; its 800×800 test window registered 27,370 strongly red samples on the second capture. The private controller lease then stopped the renderer. On a cold software renderer the plugin now allows 65 seconds for the first frame; subsequent requests retain a 20-second watchdog. No personal desktop was captured. The Qt test used an offscreen Qt window, not a running Plasma desktop: actual Folder View/widget behavior, multi-monitor desktop placement, screen lock and hardware GPU combinations still need physical testing.

References: [KWin layer mapping](https://invent.kde.org/plasma/kwin/-/blob/master/src/layershellv1window.cpp), [layer-shell protocol](https://github.com/swaywm/wlr-protocols/blob/master/unstable/wlr-layer-shell-unstable-v1.xml), [KDE wallpaper package types](https://develop.kde.org/docs/plasma/).
