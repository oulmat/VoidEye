# VoidEye portable preview (0.2.0-alpha.2)

This branch ports the native procedural wallpaper to **Linux and macOS**, with
the shared Windows 0.2.0 animation and shader source. This is an experimental
test candidate, not a production release. Native desktop integration is platform-specific.

- Shared animation, click response, per-look settings and typed EN/RU strings.
- The same authored nine GPU-rendered eyes plus Vesper, ten material modes,
  real interactive editor preview, no video playback or captured desktop.
- Vulkan on Linux, Metal on Mac; a device must support the 64,544-byte particle
  uniform binding. Unsupported devices get a diagnostic rather than a broken
  or simplified eye.
- Settings are stored separately from Windows: use an explicit --config-dir for
  fresh testing, or the default XDG / Application Support location.

## Build and smoke test
Use Rust 1.101.0 and native platform build requirements. From the repository root:

    cargo test --locked --manifest-path port/core/Cargo.toml
    cargo test --locked --manifest-path port/app/Cargo.toml
    cargo build --locked --release --manifest-path port/app/Cargo.toml

Binary: port/app/target/release/voideye-port. Built-in shaders are embedded;
Python and DXC are not required for normal builds or runtime.

    ./port/app/target/release/voideye-port --self-test --config-dir /tmp/voideye-test
    ./port/app/target/release/voideye-port --preview --config-dir /tmp/voideye-test
    ./port/app/target/release/voideye-port --settings --config-dir /tmp/voideye-test

The settings window has an explicit Start/Stop wallpaper control and owns its child.
On Linux and macOS, login startup is an explicit per-user opt-in. The macOS
login-item capability requires macOS 13 or later and may require approval in System Settings. On a supported desktop, --wallpaper creates a
nonactivating background or connects to an explicitly enabled desktop bridge. It will refuse unsafe or
unsupported sessions; it never replaces the OS wallpaper or draws an
unverified overlay over other apps.

## Support matrix (development)
- Linux X11: native build and Vulkan offscreen tests passed on Debian 13;
  desktop integration requires a compatible X11 window manager without a
  conflicting desktop window. The separate Linux test report lists actual
  window-manager results. [Linux requirements](docs/LINUX.md) · [Native QA](docs/LINUX_QA_2026-12-27.md). Actual X11/Openbox guest test: 2 vCPU and 2 GiB, restored original framebuffer on exit. The Debian candidate requires glibc 2.39+.
- Linux Wayland: experimental native background layer-shell for suitable bare
  compositors; normal KDE Plasma uses an opt-in wallpaper type. GNOME Shell 46/48/51.x (51.x API target, native verification pending)
  uses an explicitly enabled extension. The initial desktop bridge supports the
  primary monitor, capped frame transport and desktop-local pointer interaction;
  it cannot capture global pointer input. These paths require compositor-specific
  acceptance tests. See [KDE](docs/KDE_WAYLAND.md) and [GNOME](gnome/README.md).
  Do not grant raw keyboard/mouse access as a workaround.
- macOS Apple Silicon / Intel: native AppKit attachment and Metal shader path
  passed native CI for the previous alpha.1 source. Recheck the new alpha.2 build before use. Physical Finder/Spaces and downloaded-app testing remain
  required. Test bundles use ad-hoc signing and ZIP round-trip verification,
  not Developer ID or notarization; Gatekeeper may reject a downloaded app.
  [Build and test on Mac](docs/MACOS.md).
- Windows: this branch also contains the native 0.2.0 Direct3D 11 candidate.
  The portable GPU/preview paths can be validated on Windows offscreen.

Linux and macOS support opt-in user HLSL packs with prepared SPIR-V
([authoring and sample](docs/LINUX_EYE_PACKS.md)). Linux and macOS have optional tray/menu bar, login startup and power
management. Fullscreen/lock detection depends on the compositor/session. See [packs](docs/LINUX_EYE_PACKS.md),
[tray and login](docs/LINUX_TRAY_AUTOSTART.md), and [power](docs/LINUX_POWER.md).
See [macOS menu bar and login](docs/MACOS_TRAY_AUTOSTART.md) and [macOS power](docs/MACOS_POWER.md).
Native macOS pack rendering must pass the Metal smoke and physical desktop tests; the existing attachment safety policy is unchanged.
Xfce desktop ownership coexistence, additional compositor support and full
Wayland parity remain limited or experimental. GPU self-tests do not establish
native desktop support.

[Full port plan in Russian](docs/PORT_PLAN_RU.md) · [Shader pipeline](docs/SHADERS.md) ·
[GPU QA](docs/GPU_VALIDATION.md)

MIT (repository LICENSE). Portable third-party notices: THIRD_PARTY_PORT_NOTICES.txt.

![Actual X11 wallpaper framebuffer from the isolated 2-vCPU VM](docs/linux-x11-vm.png)

![Actual GNOME Shell 48 wallpaper in the isolated 320×240 Wayland test guest](docs/linux-gnome48-vm.png)
