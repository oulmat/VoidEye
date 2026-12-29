# VoidEye

> This branch contains the Windows 0.2.1 release candidate alongside **experimental Linux and macOS builds** (0.2.1). See [portable build instructions and current limitations](port/README.md).

Interactive GPU-rendered eye wallpapers. The eye follows your cursor from behind the desktop icons; click and each design reacts differently. Windows is the primary platform; Linux and macOS are experimental.

**[Download VoidEye →](https://github.com/oulmat/VoidEye/releases/latest)** · [See all nine looks](#the-nine-looks) · [Build from source](#build-from-source)

![The Void eye in motion: a silver accretion disk follows the cursor, briefly glows gold when clicked and settles back.](docs/showcase/void-in-motion.gif)

## Quick start

1. On the [latest release](https://github.com/oulmat/VoidEye/releases/latest), open **Assets** and download the Windows x64 ZIP, not the source archive.
2. Extract the **whole ZIP** to a writable folder and run **VoidEye.exe**. No installer or admin rights required. The executable is unsigned; verify the release checksum when available.
3. Pick a look in the gallery. Open its editor to change the material, or go to **System → Language / Язык** to switch between English (default) and Russian.

Linux GNOME Wayland: use the bundled Desktop Bridge from Start Wallpaper; the latest bridge supports Shell 45–51, multiple displays, and safe recovery of stale sockets. See the [portable instructions](port/README.md) for KDE, X11 and macOS. macOS packages remain experimental and are not notarized.

Closing settings leaves the wallpaper running. To stop it, choose **Exit** from the tray icon. For a windowed preview instead, run `.\VoidEye.exe --preview`.

## The nine looks

![Gallery, left to right: Original, Crimson, Terminal; Void, Corrupted, Abyss; Lacuna / Carbon, Noctiluca / Night Lace, Rubric / Vermilion Seal.](docs/showcase/eyes.jpg)

Terminal sheds glowing glyphs in sync with individual clicks. Void bends light, stars and its eyelids around a moving black hole, building its effect across repeated presses. Abyss opens into an infinite vertical fall after repeated clicks, then restores the original eye. Rubric spins a vermilion seal. The gallery and animation above are earlier captures of the application's GPU renderer.

- **Make each look your own:** choose from ten material modes, including native shading, ASCII, Braille, dots and scanlines. Adjust each look independently or reset its settings.
- **Tune the wallpaper:** choose your monitors, frame rate and rendering quality. Gaming pause is available; autostart is opt-in.
- **Keep your settings:** `VoidEye.json` lives beside the executable. When updating, exit the old instance first and keep this file and your custom `eyes/` folder.

## Build from source

The Windows build targets **Windows x64**, using Rust, Win32 and Direct3D 11. For experimental Linux (Vulkan) and macOS (Metal) builds, see [portable build instructions](port/README.md).

1. With [rustup](https://rustup.rs/) installed, select a Windows **GNU host toolchain** for this checkout, not just a cross-compilation target:
   ```powershell
   rustup toolchain install 1.101.0-x86_64-pc-windows-gnu
   rustup override set 1.101.0-x86_64-pc-windows-gnu
   ```
2. Download the **msvcrt x86_64** ZIP from [LLVM-MinGW 20261215](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261215). Extract it so `bin/` is directly inside `.tools/llvm-mingw-20261215-msvcrt-x86_64/`.
3. From the repository root in PowerShell:
   ```powershell
   .\scripts\build.ps1
   ```
   The first build fetches Cargo dependencies. Use `-Offline` once they are cached. The output is `dist/VoidEye.exe`; if it is running, the script stages `VoidEye-next.exe` instead.

[Create a custom eye pack](docs/graphics/EYE_PACKS.md) · [Shader source layout](docs/graphics/shader-layout.md) · [Contribute a translation](docs/ui/localization.md) · [Windows CI and release packaging](docs/windows-ci.md)

## License

VoidEye is [MIT licensed](LICENSE). Dependencies retain their own [licenses and notices](THIRD_PARTY_NOTICES.txt).
