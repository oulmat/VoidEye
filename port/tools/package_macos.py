#!/usr/bin/env python3
"""Bundle an existing thin macOS build. No signer, downloads, sudo or installs."""
import argparse
import os
from pathlib import Path
import plistlib
import re
import shutil
import struct
import tempfile

ROOT = Path(__file__).resolve().parents[2]
CPU = {"arm64": 0x0100000C, "x86_64": 0x01000007}

def minimum_os(path, arch):
    """Reject wrong platforms/architectures, universal binaries, objects and truncated headers."""
    with path.open("rb") as f:
        header = f.read(32)
        if len(header) != 32:
            raise ValueError("truncated Mach-O header")
        magic, cpu, _, kind, count, size, _, _ = struct.unpack("<8I", header)
        if magic != 0xFEEDFACF or cpu != CPU[arch] or kind != 2:
            raise ValueError("expected a thin 64-bit Mach-O executable for " + arch)
        if not (0 < count <= size // 8 and size <= 32*1024*1024):
            raise ValueError("invalid load-command bounds")
        cmds = f.read(size)
        if len(cmds) != size:
            raise ValueError("truncated Mach-O load commands")
    pos, minos = 0, None
    for _ in range(count):
        if pos + 8 > size:
            raise ValueError("truncated load command")
        cmd, n = struct.unpack_from("<II", cmds, pos)
        if n < 8 or n % 8 or pos + n > size:
            raise ValueError("invalid load command")
        if cmd == 0x32:  # struct build_version_command, platform macOS
            if n < 24:
                raise ValueError("invalid LC_BUILD_VERSION")
            platform, minimum = struct.unpack_from("<II", cmds, pos + 8)
            if platform != 1:
                raise ValueError("binary targets a non-macOS Apple platform")
            minos = minimum
        elif cmd == 0x24:  # LC_VERSION_MIN_MACOSX (older Intel toolchains)
            if n < 16:
                raise ValueError("invalid LC_VERSION_MIN_MACOSX")
            minos = struct.unpack_from("<I", cmds, pos + 8)[0]
        pos += n
    if pos != size or not minos:
        raise ValueError("did not find a macOS deployment target")
    return f"{minos >> 16}.{minos >> 8 & 255}.{minos & 255}"

def bundle(binary, dst, arch):
    if os.name != "posix":
        raise ValueError("use a macOS/POSIX filesystem to preserve the executable bit")
    binary = binary.resolve(strict=True)
    dst = dst.absolute()
    if not binary.is_file() or dst.suffix != ".app" or not dst.parent.is_dir():
        raise ValueError("need a compiled executable and a new .app in an existing directory")
    if os.path.lexists(dst):
        raise ValueError("destination exists; refusing to overwrite " + str(dst))
    floor = minimum_os(binary, arch)
    manifest = (ROOT / "port/app/Cargo.toml").read_text(encoding="utf-8")
    version = re.search(r'^version\s*=\s*"(\d+\.\d+\.\d+)(?:[-+][^"]+)?"', manifest, re.M)
    if not version:
        raise ValueError("missing package version")
    info = {"CFBundleExecutable": "voideye-port", "CFBundleIdentifier": "io.github.oulmat.voideye",
            "CFBundleName": "VoidEye", "CFBundleDisplayName": "VoidEye", "CFBundlePackageType": "APPL",
            "CFBundleInfoDictionaryVersion": "6.0", "CFBundleVersion": "1",
            "CFBundleShortVersionString": version[1], "LSMinimumSystemVersion": floor,
            "NSHighResolutionCapable": True, "NSPrincipalClass": "NSApplication"}
    # Prepare in a unique sibling; do not overwrite existing apps or touch /Applications.
    with tempfile.TemporaryDirectory(prefix=".voideye-build-", dir=dst.parent) as tmp:
        contents = Path(tmp) / "Contents"
        (contents / "MacOS").mkdir(parents=True)
        resources = contents / "Resources"
        resources.mkdir()
        target = contents / "MacOS/voideye-port"
        shutil.copyfile(binary, target)
        target.chmod(0o755)
        for notice in ("LICENSE", "THIRD_PARTY_NOTICES.txt", "RUST-LIBRARY-COPYRIGHT.html"):
            shutil.copyfile(ROOT / notice, resources / notice)
        shutil.copyfile(ROOT / "port/THIRD_PARTY_PORT_NOTICES.txt", resources / "THIRD_PARTY_PORT_NOTICES.txt")
        (contents / "Info.plist").write_bytes(plistlib.dumps(info))
        dst.mkdir()  # exclusive even if another run races
        contents.rename(dst / "Contents")
    print(f"{dst} ({arch}; binary deployment target {floor}; no Developer ID signature or notarization added)")

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--arch", choices=CPU, required=True)
    args = parser.parse_args()
    try:
        bundle(args.binary, args.output, args.arch)
    except (OSError, ValueError) as err:
        parser.exit(1, "VoidEye packaging: " + str(err) + "\n")

if __name__ == "__main__":
    main()
