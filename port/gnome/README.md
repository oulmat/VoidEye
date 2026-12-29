# GNOME Wayland • Desktop Bridge 3

## Start and stop

Extract the full Linux archive into a new directory. Close older VoidEye instances. Run `./voideye-port --settings`, choose displays or leave all selected, and press **Start Wallpaper**. Confirm the per-user **Install / enable** prompt to use the adjacent `voideye@oulmat.github.io.shell-extension.zip`. Only this action can install, update or enable the extension. No downloads, sudo or Shell restart are involved.

Signal Studio checks the Shell major, the user's installed metadata and the session's extension info. It refuses to overwrite an unknown or newer copy. When GNOME recognizes the new version, the app requests enable and checks the active state and v3 socket. GNOME may keep an older module loaded or miss a newly installed extension until the next session. If prompted, save work, log out and back in once, then press **Start Wallpaper** again. No reboot is needed. A disabled global extensions switch or a Shell error needs attention in Extensions. Keep version validation enabled.

**Stop Wallpaper** or closing the controller releases the desktop. To remove the extension, first stop the wallpaper, then run

```sh
gnome-extensions disable voideye@oulmat.github.io
gnome-extensions uninstall voideye@oulmat.github.io
```

Manual install is also possible with `gnome-extensions install ./voideye@oulmat.github.io.shell-extension.zip` followed by `gnome-extensions enable voideye@oulmat.github.io` after discovery. Preview runs independently.

## Frame ownership and scheduling

* The extension owns one socket in a private, user-owned runtime directory and accepts one same-user client. The renderer creates a new, random, mode 0600 sparse 64 MiB file there. VEM3 carries 16 random bytes, never a path. Shell validates the file, maps it read-only and acknowledges with its first VEQ3. Rust unlinks the file immediately after that acknowledgement. The open handles retain it until disconnect. Neither side truncates a published mapping. A conflicting socket is never forcibly removed.
* One 1,288-byte VEQ3 grants one batch. Up to 16 records identify outputs, physical dimensions, local pointer, click and fullscreen. The renderer submits each active output before polling mapped staging buffers in the wallpaper child. It writes the padded rows directly into consecutive file regions. A 140-byte VER3 identifies the batch, period and per-output dimensions or pause/removal. Plasma still uses its own v1 socket protocol.
* Shell reads and writes only small control packets asynchronously. The serial, topology generation, bounds and aligned strides are checked before using [GBytes slices](https://docs.gtk.org/glib/ctor.Bytes.new_from_bytes.html). Only the next request releases the batch for rewriting. No JS pixel arrays, growing frame queue or GPU waits in Shell. [St image upload](https://github.com/GNOME/gnome-shell/blob/51.2/src/st/st-image-content.c) still creates a Cogl texture synchronously. GPU readback, the shared file write and texture upload cost bandwidth. This is not zero-copy. The version-spanning GJS image API takes bytes and offers no equivalent portable dma-buf import with synchronization.
* Native backing pixels are the starting point. Each active output gets a share of the 64 MiB including 256-byte pitch, up to 8192 per edge and the device limit. Two UHD outputs fit at 100%. The staging and render textures are additional allocations. Software Vulkan uses the existing lower resolution and FPS policy. Sustained missed renderer deadlines lower scale in 12.5 percentage point steps to 50%. Sustained headroom restores it. The app FPS limit, 60 Hz ceiling and battery cap still apply. Shell also spaces requests by at least four times the smoothed upload cost. Deadlines include time already spent rendering. Missed timer ticks are skipped.
* One non-reactive actor per output lives inside the [Shell background group](https://github.com/GNOME/gnome-shell/blob/51.2/js/ui/layout.js). Modals suppress input only. Workspace transitions and Overview create independent background actors. A reversible BackgroundManager adapter attaches the same image to newly created workspace backgrounds. Shell still owns windows, focus, screenshot composition, icons and wallpaper preferences. The last texture stays during pause. Lock stops new rendering, gaming mode pauses fullscreen outputs. Only confirmed native background presses propagate to the renderer. Desktop icon windows are excluded, including any transparent area they own.
* Mutter connector names match Wayland output names used by Signal Studio. Shell coordinates are converted relative to each logical monitor before applying backing scale. A mirrored group is one logical output. Monitor changes invalidate outstanding replies. An explicitly selected missing connector receives no replacement display.
* Inspect Shell logs after stopping for mean request-to-upload time and batch rate after warm-up. These include IPC and scheduling, exclude the first batch and do not measure display scan-out. Pauses reduce the average rate.

## API targets

The metadata targets Shell 45 through 51, including 51.x. Source checks covered background groups, monitor scale and picking across these majors. [45–47 St.ImageContent](https://github.com/GNOME/gnome-shell/blob/47.0/src/st/st-image-content.h) inherits [Clutter.Image](https://github.com/GNOME/mutter/blob/47.0/clutter/clutter/clutter-image.c). [48 and later](https://github.com/GNOME/gnome-shell/blob/48.0/src/st/st-image-content.h) require an explicit Cogl context. [Newer monitor managers](https://github.com/GNOME/mutter/blob/49.0/src/meta/meta-monitor-manager.h) expose monitor enumeration. Older versions use an asynchronous [DisplayConfig](https://github.com/GNOME/mutter/blob/48.0/data/dbus-interfaces/org.gnome.Mutter.DisplayConfig.xml) query when the topology changes. The native Wayland predicate takes precedence where present. Otherwise the session must report Wayland. The [Shell extension cache](https://github.com/GNOME/gnome-shell/blob/51.2/js/ui/extensionSystem.js) can require a new login. Private Shell APIs and third-party extensions still need desktop testing.

## Development

Run `node port/gnome/test-compat.mjs`, `node port/gnome/test-wire.mjs`, `node port/gnome/test-lifecycle.mjs` and Linux `cargo test --manifest-path port/app/Cargo.toml gnome`. The Node scene uses mocks. Run `python3 port/gnome/test_renderer.py /absolute/path/to/voideye-port` on Linux for an isolated Vulkan peer test. Package with `python3 port/gnome/package_extension.py ./voideye@oulmat.github.io.shell-extension.zip`. See [validation notes](QA.md) for what was run.
