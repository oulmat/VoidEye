# GNOME Wayland: VoidEye Desktop Bridge (experimental)

The extension paints **the application’s actual animated eye**, not a substitute animation. It adds just one non-reactive actor to GNOME’s existing background group, underneath desktop-icon windows and normal applications. It never replaces GNOME Shell, its wallpaper preference, or a desktop-icons extension.

## First start (no sudo)

In the packaged Linux build, press **Start Wallpaper** then confirm **Install / enable** if the local bridge is missing. VoidEye checks the Shell major version, upgrades only its own old per-user extension from the bundled ZIP, and enables it when recognized by GNOME. If a new login is needed, VoidEye tells you to save your work and log out/in; press Start Wallpaper again. Preview, normal startup and login autostart never install an extension silently. No global version checks are disabled.

## Manual setup (alternative)

1. Verify your GNOME Shell major version with `gnome-shell --version`. This experimental package targets **46, 48 and 51.x (including 51.2)**, Wayland only. Do not disable GNOME’s version checks. Preview works independently without this extension.
2. From the extracted Linux build: `gnome-extensions install ./voideye@oulmat.github.io.shell-extension.zip`. For an intentional upgrade of your existing copy, add `--force`. If GNOME does not discover a newly installed extension yet, log out and back in once.
3. Explicitly enable it: `gnome-extensions enable voideye@oulmat.github.io`. This only enables the bridge. It does not start VoidEye or enable autostart.
4. Open VoidEye and press **Start Wallpaper**. Version 1 paints the **primary monitor only**. Leave the app’s explicit monitor list empty. Stop Wallpaper or close the controller to restore the normal background.
5. To remove: stop the wallpaper, then `gnome-extensions disable voideye@oulmat.github.io` and `gnome-extensions uninstall voideye@oulmat.github.io`.

From source, first package with `python3 port/gnome/package_extension.py ./voideye@oulmat.github.io.shell-extension.zip`. A malformed, missing or disabled bridge produces a visible error; no ordinary covering window is used as a fallback.

## What v1 does and does not do

- Displays one bounded RGBA frame at a time, using VoidEye’s Vulkan renderer/settings. The long edge is capped at 768 pixels (360,000 pixels total), 20 FPS max. A software GPU goes lower; this first bridge intentionally trades resolution for bounded readback and memory use. It is not zero-copy or full-resolution.
- Sends pointer samples **only above the exposed desktop**; no key events, input grabs, screen capture, network listener, or forwarding the pointer over application windows. Desktop-icon handlers still own their input. A fast click between sampled frames can be missed.
- Stops requesting frames on lock/overview; fullscreen requests contain no pointer, and the renderer can pause for gaming mode. A disconnected renderer has its actor removed. The desktop image itself is never changed.
- One active renderer per user runtime dir. The socket is only in the owner’s private `XDG_RUNTIME_DIR`; a stale or conflicting socket is not forcibly replaced. A logout/login of the last session clears the runtime directory. Do not weaken file permissions.
- Independent monitor selection, additional monitors, Shell versions other than the listed ones, multiple simultaneous GNOME sessions per user, and full-resolution DMA-BUF transport are not supported by this first bridge.

## Checks

`node port/gnome/test-compat.mjs`, `node port/gnome/test-wire.mjs` and `rustc --test port/gnome/wire.rs -o /tmp/voideye-wire-tests && /tmp/voideye-wire-tests` exercise the binary protocol independently. On Linux, `python3 port/gnome/test_renderer.py /path/to/voideye-port` connects an isolated mock compositor to the real wallpaper command. A mock-peer result is **not** a Shell desktop test.

Verified on GNOME Shell/Mutter 48.7 in an isolated Debian Wayland session: a real Vulkan software renderer delivered 91 authored frames, a foreground GTK app accepted a click, stopping restored the previous desktop, and disabling removed the socket. GNOME 46 and 51.x are API targets, not separately runtime-tested versions. Bridge v2 adds the GNOME 51 metadata and handles removal of the legacy Mutter Wayland predicate; the wire protocol remains v1. The GNOME 51.2 background group, pointer picking and image upload APIs were checked against upstream source. Real GNOME 51.2 desktop testing is still required. A physical GPU, GNOME lock/unlock, and a third-party desktop-icons extension still need desktop testing.

Manual desktop check: start from Settings, test an icon and the background context menu, switch looks, cover the eye with an application and fullscreen it, lock/unlock, stop and disable the extension. The original background should reappear, no icons or windows should move, and other monitors should be unchanged.

Compatibility references: [GNOME extension layout and installation](https://gjs.guide/extensions/overview/anatomy.html), [Shell 46 background group](https://github.com/GNOME/gnome-shell/blob/46.0/js/ui/layout.js), [Mutter 46 ClutterImage](https://github.com/GNOME/mutter/blob/46.0/clutter/clutter/clutter-image.h), [Shell 48 StImageContent](https://github.com/GNOME/gnome-shell/blob/48.0/src/st/st-image-content.h).
