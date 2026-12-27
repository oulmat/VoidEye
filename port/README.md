# VoidEye portable preview (0.2.0-alpha.1)

This branch ports the native procedural wallpaper to **Linux and macOS**, with
the stable Windows v0.1.1 application left unchanged. This is an experimental
test candidate, not a production release.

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

The settings window has an explicit Start/Stop wallpaper control, never
autostarts, and owns its child. On a supported desktop, --wallpaper uses a
nonactivating, click-through background window. It will refuse unsafe or
unsupported sessions; it never replaces the OS wallpaper or draws an
unverified overlay over other apps.

## Support matrix (development)
- Linux X11: native build and Vulkan offscreen tests passed on Debian 13;
  desktop integration requires a compatible X11 window manager without a
  conflicting desktop window. The separate Linux test report lists actual
  window-manager results. [Linux requirements](docs/LINUX.md) · [Native QA](docs/LINUX_QA_2026-12-27.md). Actual X11/Openbox guest test: 2 vCPU and 2 GiB, restored original framebuffer on exit. The Debian candidate requires glibc 2.39+.
- Linux Wayland: windowed preview may work; global tracking/background mode
  is not supported in this candidate and must fail safely. Do not grant raw
  keyboard/mouse access as a workaround.
- macOS Apple Silicon / Intel: native AppKit attachment and Metal shader path
  passed native CI. Physical Finder/Spaces and downloaded-app testing remain
  required. Test bundles use ad-hoc signing and ZIP round-trip verification,
  not Developer ID or notarization; Gatekeeper may reject a downloaded app.
  [Build and test on Mac](docs/MACOS.md).
- Windows: use stable v0.1.1 for wallpaper. This branch's GPU/preview paths
  can also be validated on Windows offscreen. The original executable and
  DirectX shaders are not replaced.

External editable HLSL eye packs, system tray/autostart, gaming detection, power
management and every compositor's desktop implementation are not at full
Windows parity. Do not infer native wallpaper success from a GPU self-test.

[Full port plan in Russian](docs/PORT_PLAN_RU.md) · [Shader pipeline](docs/SHADERS.md) ·
[GPU QA](docs/GPU_VALIDATION.md)

MIT (repository LICENSE). Portable third-party notices: THIRD_PARTY_PORT_NOTICES.txt.

![Actual X11 wallpaper framebuffer from the isolated 2-vCPU VM](docs/linux-x11-vm.png)
