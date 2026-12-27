# VoidEye

Interactive, GPU-rendered eye wallpapers for Windows, written in Rust and HLSL.

VoidEye follows your cursor, blinks and reacts to clicks. Every look has its own visual style, motion and response effects. It runs natively with Win32 and Direct3D 11, behind your desktop icons.

## Features
- Nine built-in animated designs: Original, Crimson, Terminal, Void, Corrupted, Abyss, Lacuna, Noctiluca and Rubric.
- Individual click reactions, gaze tracking with inertia, idle animation and custom materials.
- ASCII, Braille, dots, scanlines and other texture modes; per-look controls and reset.
- English and Russian UI; language and look settings are stored locally.
- Multiple monitors, configurable rendering quality/FPS, gaming pause and opt-in autostart.
- Local custom eye packs; sample Vesper shader and manifest included.

## Quick start
On a supported 64-bit Windows PC, extract the portable release into a writable local folder and double-click VoidEye.exe. No installer or admin rights required. Select a look in the gallery, customize it in the editor, and use System for performance and System → Language / Язык for language switching. Closing settings leaves the wallpaper running; choose Exit from the tray to restore normal desktop visibility. Autostart is off by default.

Your configuration is stored beside the EXE in VoidEye.json. The application does not replace the original wallpaper file. If it cannot safely attach beneath desktop icons, it reports an error instead of covering other windows. Use --preview for a separate preview.

If upgrading, exit the existing instance via the tray first. Do not run two instances simultaneously. Preserve your VoidEye.json and any custom eyes folders.

## Build from source
Requires Windows x64, Rust with the x86_64-pc-windows-gnu host toolchain, and the portable LLVM-MinGW msvcrt x64 toolchain. The build is intentionally pinned to the tested linker setup.

1. Install Rust via rustup and select the x86_64-pc-windows-gnu toolchain.
2. Extract the LLVM-MinGW 20261215 msvcrt x86_64 package from the official mstorsjo/llvm-mingw release into .tools/llvm-mingw-20261215-msvcrt-x86_64 (the bin/ directory must be directly inside it).
3. In PowerShell, from the source directory, run:

    .\scripts\build.ps1

   The first build fetches Cargo dependencies. For subsequent offline builds, use .\scripts\build.ps1 -Offline. Output: dist/VoidEye.exe.
4. To run a GPU self-test without attaching to the desktop:

    Start-Process .\dist\VoidEye.exe -ArgumentList '--self-test','--report','self-test.json' -Wait

The build script stages a side-by-side update if VoidEye.exe is running. It will not stop an existing wallpaper or replace modified local eye packs.

## Contributing translations
[Localization guide](docs/ui/localization.md).

## Custom eyes
See [Eye Packs](docs/graphics/EYE_PACKS.md). The source includes the built-in shader sources and the optional Vesper example, without personal configs, test outputs, media, or development caches.


