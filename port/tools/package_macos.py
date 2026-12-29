#!/usr/bin/env python3
"""Package a thin macOS build with verified ad-hoc signing. Not notarized."""
import argparse
import hashlib
import os
from pathlib import Path
import plistlib
import re
import shutil
import struct
import stat
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
CPU = {"arm64": 0x0100000C, "x86_64": 0x01000007}
HELPER_PATH = Path("Contents/Helpers/VoidEyeWallpaper.app")
HELPER_ID = "io.github.oulmat.voideye.wallpaper"
LOGIN_PATH = Path("Contents/Library/LoginItems/VoidEyeLogin.app")
LOGIN_ID = "io.github.oulmat.voideye.login"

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
        # Author tools/examples are immutable signed resources, not the live
        # pack folder. The user copies the sample into Application Support.
        pack_tools = resources / "pack-tools"
        pack_tools.mkdir()
        for source in ("port/tools/prepare_linux_pack.py", "port/docs/LINUX_EYE_PACKS.md"):
            shutil.copyfile(ROOT / source, pack_tools / Path(source).name)
        shutil.copytree(ROOT / "port/examples/neon-seam", pack_tools / "neon-seam")
        (contents / "Info.plist").write_bytes(plistlib.dumps(info))
        # A distinct LaunchServices identity, not a second invocation of the
        # normal foreground app's executable. LSUIElement permits accessory
        # windows but no Dock/menu entry; LSBackgroundOnly is not appropriate.
        helper_contents = Path(tmp) / HELPER_PATH / "Contents"
        (helper_contents / "MacOS").mkdir(parents=True)
        helper_target = helper_contents / "MacOS/voideye-port"
        shutil.copyfile(binary, helper_target)
        helper_target.chmod(0o755)
        shutil.copytree(resources, helper_contents / "Resources")
        agent_info = dict(info, CFBundleIdentifier=HELPER_ID,
                          CFBundleName="VoidEye Wallpaper", CFBundleDisplayName="VoidEye Wallpaper",
                          LSUIElement=True)
        (helper_contents / "Info.plist").write_bytes(plistlib.dumps(agent_info))
        # The login launcher is a separate LS identity, never the wallpaper
        # window owner. The shared executable dispatches this bundle before
        # creating any settings or wallpaper state.
        login_contents = Path(tmp) / LOGIN_PATH / "Contents"
        (login_contents / "MacOS").mkdir(parents=True)
        login_target = login_contents / "MacOS/voideye-port"
        shutil.copyfile(binary, login_target)
        login_target.chmod(0o755)
        shutil.copytree(resources, login_contents / "Resources")
        login_info = dict(info, CFBundleIdentifier=LOGIN_ID,
                          CFBundleName="VoidEye Login", CFBundleDisplayName="VoidEye Login",
                          LSUIElement=True)
        (login_contents / "Info.plist").write_bytes(plistlib.dumps(login_info))
        dst.mkdir()  # exclusive even if another run races
        contents.rename(dst / "Contents")
    print(f"Prepared bundle layout: {arch}, binary deployment target {floor}", flush=True)

def tool(*args, check=True, timeout=120):
    """Run the system tool, show its output, and propagate real failures."""
    completed = subprocess.run([str(x) for x in args], stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, errors="replace", timeout=timeout)
    if completed.stdout:
        print(completed.stdout, end="" if completed.stdout.endswith("\n") else "\n", flush=True)
    if check and completed.returncode:
        raise ValueError(f"{args[0]} failed with status {completed.returncode}")
    return completed

def sha256(path):
    with path.open("rb") as f:
        digest = hashlib.sha256()
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()

def verify_app(app, arch, identifier, agent):
    info_path = app / "Contents/Info.plist"
    info = plistlib.loads(info_path.read_bytes())
    if (info.get("CFBundleExecutable") != "voideye-port" or
            info.get("CFBundleIdentifier") != identifier or
            info.get("CFBundlePackageType") != "APPL" or
            info.get("LSUIElement", False) is not agent or info.get("LSBackgroundOnly", False)):
        raise ValueError("unexpected signed bundle identity")
    binary = app / "Contents/MacOS/voideye-port"
    resources = app / "Contents/_CodeSignature/CodeResources"
    for path in (info_path, binary, resources):
        if path.is_symlink() or not path.is_file() or path.stat().st_size == 0:
            raise ValueError("missing/invalid signed bundle file: " + str(path))
    mode = stat.S_IMODE(binary.stat().st_mode)
    if mode != 0o755 or not os.access(binary, os.X_OK):
        raise ValueError(f"executable permissions not preserved: {oct(mode)}")
    if minimum_os(binary, arch) != info.get("LSMinimumSystemVersion"):
        raise ValueError("signed binary does not match bundle architecture/deployment target")
    tool("/usr/bin/plutil", "-lint", info_path)
    if tool("/usr/bin/lipo", "-archs", binary).stdout.split() != [arch]:
        raise ValueError("unexpected signed executable architecture")
    tool("/usr/bin/codesign", "--verify", "--deep", "--strict", "--verbose=4", app)
    desc = tool("/usr/bin/codesign", "--display", "--verbose=4", app)
    if "Signature=adhoc" not in desc.stdout.splitlines():
        raise ValueError("expected an ad-hoc signature of the complete bundle")
    print(f"Bundle seal verified: {identifier}, {arch}, executable {oct(mode)}, SHA256 {sha256(binary)}", flush=True)

def verify_signed_bundle(app, arch):
    """Verify all identities and their complete resource seals."""
    verify_app(app / LOGIN_PATH, arch, LOGIN_ID, True)
    verify_app(app / HELPER_PATH, arch, HELPER_ID, True)
    verify_app(app, arch, "io.github.oulmat.voideye", False)
    # Compare every file, including the seal, before and after the ZIP round trip.
    # The bundle intentionally contains only ordinary files and directories.
    payload = {}
    for path in sorted(app.rglob("*")):
        if path.is_symlink():
            raise ValueError("unexpected symlink in packaged app: " + str(path))
        if path.is_file():
            payload[path.relative_to(app).as_posix()] = (sha256(path), stat.S_IMODE(path.stat().st_mode))
        elif not path.is_dir():
            raise ValueError("unexpected non-file in packaged app: " + str(path))
    return payload

def gatekeeper_diagnostic(app):
    # Integrity and Gatekeeper trust are distinct. The assessment is read-only;
    # it does not clear quarantine, authorize an exception or claim notarization.
    try:
        print(f"Gatekeeper diagnostic for {app.name}:", flush=True)
        result = tool("/usr/sbin/spctl", "--assess", "--type", "execute", "--verbose=4",
                      app, check=False, timeout=20)
        if result.returncode:
            print(f"Gatekeeper diagnostic: REJECTED/UNAVAILABLE (spctl status {result.returncode})", flush=True)
        else:
            print("Gatekeeper diagnostic: local assessment accepted; quarantined download still unverified", flush=True)
    except (OSError, subprocess.TimeoutExpired) as err:
        print(f"Gatekeeper diagnostic: UNKNOWN ({err})", flush=True)
    print("Signing identity: ad-hoc only; Developer ID: absent; Apple notarization: absent.", flush=True)

def package_signed(binary, dst, arch, archive=None):
    if sys.platform != "darwin":
        raise ValueError("signed packaging requires native macOS codesign/ditto tools")
    dst = dst.absolute()
    if dst.suffix != ".app" or not dst.parent.is_dir() or os.path.lexists(dst):
        raise ValueError("need a new .app in an existing output directory")
    if archive is not None:
        archive = archive.absolute()
        if (archive.suffix != ".zip" or archive.parent.resolve() != dst.parent.resolve()
                or os.path.lexists(archive)):
            raise ValueError("need a new .zip beside the output .app (no overwriting)")
    # Nothing is published until the signed bundle and (when requested) newly
    # extracted archive both pass verification. No existing app is touched.
    with tempfile.TemporaryDirectory(prefix=".voideye-signed-", dir=dst.parent) as tmp:
        stage = Path(tmp)
        app = stage / dst.name
        bundle(binary, app, arch)
        # Sign nested code explicitly inside-out. Do not use --deep to sign.
        # All resource sets must be final before the parent seal is created.
        tool("/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", app / LOGIN_PATH)
        tool("/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", app / HELPER_PATH)
        tool("/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none", app)
        sealed = verify_signed_bundle(app, arch)
        if archive is not None:
            candidate = stage / "candidate.zip"
            unpacked = stage / "roundtrip"
            unpacked.mkdir()
            tool("/usr/bin/ditto", "-c", "-k", "--keepParent", app, candidate)
            tool("/usr/bin/ditto", "-x", "-k", candidate, unpacked)
            extracted = unpacked / dst.name
            if verify_signed_bundle(extracted, arch) != sealed:
                raise ValueError("ZIP round trip changed signed bundle bytes or file permissions")
            print("ZIP round trip: PASS (strict signature, all file hashes/modes, Mach-O and executable permission)", flush=True)
            gatekeeper_diagnostic(extracted)
            gatekeeper_diagnostic(extracted / HELPER_PATH)
            gatekeeper_diagnostic(extracted / LOGIN_PATH)
        else:
            gatekeeper_diagnostic(app)
            gatekeeper_diagnostic(app / HELPER_PATH)
            gatekeeper_diagnostic(app / LOGIN_PATH)
        dst.mkdir()  # exclusive even if another run races
        (app / "Contents").rename(dst / "Contents")
        if archive is not None:
            # Exclusive, same-directory publication of the already verified ZIP.
            os.link(candidate, archive)
        print("Package integrity: PASS; ad-hoc test candidate only, not a Gatekeeper-trusted release.", flush=True)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--arch", choices=CPU, required=True)
    parser.add_argument("--zip", type=Path, help="create and verify a new signed ZIP beside the .app")
    args = parser.parse_args()
    try:
        package_signed(args.binary, args.output, args.arch, args.zip)
    except (OSError, ValueError, subprocess.SubprocessError) as err:
        parser.exit(1, "VoidEye packaging: " + str(err) + "\n")

if __name__ == "__main__":
    main()
