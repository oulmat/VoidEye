# Windows CI and release artifacts

[Windows CI](https://github.com/oulmat/VoidEye/actions/workflows/windows.yml) runs on pushes, pull requests and manual dispatch. The Windows Server 2025 x64 job checks the generated shader, installs Rust 1.101.0 (Windows GNU **host**, not just a cross target) and the [pinned LLVM-MinGW msvcrt x64 release](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261215). It verifies the upstream ZIP's SHA-256 **before** extraction, fetches the dependencies from `Cargo.lock`, runs the default unit and integration tests offline, then builds using `scripts/build.ps1 -Offline`.

The hosted job does not attach wallpaper, register autostart, or run the explicitly ignored hardware/desktop tests. Check a release candidate on a real Windows desktop before publishing: start it from an empty writable folder, verify a look change and the language toggle, then exit from the tray.

**To publish a new Windows build:**
1. Update the package version and portable README for the intended release; commit the reviewed source. Create a new tag for that commit, without moving an existing tag. CI rejects version tags such as `v0.2.0` if they disagree with `Cargo.toml`.
2. Open the successful **Windows CI** run for that exact tag and commit. Download `VoidEye-<version>-windows-x64.zip` and the matching `.zip.sha256`. These are two direct downloads, not an installer or a source archive.
3. Compare `Get-FileHash -Algorithm SHA256 .\VoidEye-<version>-windows-x64.zip` with the checksum and smoke-test the extracted portable as above. Attach the unchanged ZIP and checksum to a new GitHub Release for that tag.

CI only creates temporary Actions artifacts (14 days, subject to repository retention limits). Its token has read-only repository access. It **never** publishes a release or replaces an asset on an existing release. The public download is [GitHub Releases](https://github.com/oulmat/VoidEye/releases/latest).

**Local equivalent:** check `python scripts/assemble-shaders.py --check` (Python 3), install the same GNU Rust/LLVM-MinGW setup described in README, run `. ./scripts/env.ps1`, then `& $CargoExe fetch --locked` and `& $CargoExe test --release --locked --offline --bins --tests`. From a clean checkout run `./scripts/build.ps1 -Offline`, followed by `python scripts/ci/package-windows.py` (Python 3.11+). Packages are written to `dist/ci/`; an existing archive is not overwritten. Use a clean checkout with no running app: if the local build outputs `VoidEye-next.exe`, it is **not** a release build for packaging.

Packaging uses an allowlist: the new executable, launch notes, MIT license, dependency notices and the stock Vesper shader/manifest. It does not collect settings, local custom eye packs, build caches, screenshots, music or test artifacts.
