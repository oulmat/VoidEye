#!/usr/bin/env python3
"""Verify the frozen Intel CI artifact before rerunning only its native fixture.

No package is rebuilt or modified. This is intentionally pinned, not a way to
reuse an arbitrary artifact when application code has changed.
"""
import argparse
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import subprocess
import sys
import zipfile

from package_macos import verify_signed_bundle

SOURCE_COMMIT = "960585b52d825e45c87c5349a256860c890a0243"
SOURCE_RUN = 52210635324
ARTIFACT_ID = 18016272323
ARTIFACT_NAME = "experimental-macos-x64-unverified"
ARTIFACT_SHA256 = "a58a0895b06eaf0629a6e009bad7f67cd74d808ec7f277db47e505b799a01853"
PACKAGE = "VoidEye-0.2.0-alpha.1-macos-x64-test.zip"
SUMS = "SHA256SUMS.txt"
QA = "QA_STATUS.txt"
OLD_QA = "SOURCE_QA_STATUS.txt"
ALLOWED_CHANGES = {
    ".github/workflows/portable.yml", ".github/workflows/windows.yml",
    ".github/workflows/macos-intel-runtime.yml",
    "port/tools/macos_wallpaper_start_smoke.py", "port/tools/test_macos_wallpaper_start_smoke.py",
    "port/tools/intel_runtime_retest.py", "port/tools/test_intel_runtime_retest.py",
}
EXPECTED_MEMBERS = {PACKAGE, SUMS, QA}
MAX_ZIP = 256 * 1024 * 1024
MAX_TEXT = 256 * 1024
REQUIRED_PRIOR = [
    "Rust build and unit tests: passed",
    "AppKit desktop smoke: passed",
    "Metal offscreen smoke: passed",
    "ZIP round trip: PASS",
    "Package integrity: PASS",
    "Packaged runtime Start/Stop: FAIL",
]

@dataclass(frozen=True)
class Pin:
    digest: str = ARTIFACT_SHA256
    run: int = SOURCE_RUN
    artifact: int = ARTIFACT_ID
    name: str = ARTIFACT_NAME
    source: str = SOURCE_COMMIT

def sha(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()

def validate_diff(changed):
    extra = set(changed) - ALLOWED_CHANGES
    if extra:
        raise ValueError("not a fixture-only change; rebuild instead: " + ", ".join(sorted(extra)))

def check_fixture_tree(repo, pin=Pin()):
    def git(*args):
        return subprocess.check_output(["git", "-C", str(repo), *args], stderr=subprocess.STDOUT)
    git("merge-base", "--is-ancestor", pin.source, "HEAD")
    if git("status", "--porcelain", "--untracked-files=no").strip():
        raise ValueError("checkout contains tracked local changes")
    changed = git("diff", "--name-only", "-z", "--no-renames", pin.source, "HEAD").decode("utf-8").split("\0")
    validate_diff(p for p in changed if p)

def verify_metadata(meta, pin=Pin()):
    run = meta.get("workflow_run") or {}
    if (meta.get("id"), meta.get("name"), meta.get("expired"), meta.get("digest"),
        run.get("id"), run.get("head_sha")) != (
        pin.artifact, pin.name, False, "sha256:" + pin.digest, pin.run, pin.source
    ):
        raise ValueError("artifact metadata does not match the pinned Intel candidate")

def safe_inner_zip(package):
    # ditto preserves executable modes / Apple's resource metadata. Verify
    # paths/types/size first, including entries not part of the app itself.
    seen = set()
    with zipfile.ZipFile(package) as z:
        total = 0
        for member in z.infolist():
            name = member.filename
            parts = name.rstrip("/").split("/")
            path = PurePosixPath(name)
            if (not name or "\\" in name or "\x00" in name or path.is_absolute()
                    or any(p in ("", ".", "..") for p in parts)
                    or parts[0] not in ("VoidEye.app", "__MACOSX")
                    or member.flag_bits & 1):
                raise ValueError("unsafe or unexpected inner ZIP member: " + repr(name))
            folded = name.rstrip("/").casefold()
            if folded in seen:
                raise ValueError("duplicate or case-colliding ZIP member: " + repr(name))
            seen.add(folded)
            mode = (member.external_attr >> 16) & 0xFFFF
            if stat.S_IFMT(mode) not in (0, stat.S_IFREG, stat.S_IFDIR):
                raise ValueError("inner ZIP includes non-regular file: " + repr(name))
            total += member.file_size
            if total > 512 * 1024 * 1024:
                raise ValueError("oversized inner ZIP")
        if "voideye.app/contents/macos/voideye-port" not in seen:
            raise ValueError("inner ZIP does not contain the main app executable")

def validate_outer(archive, meta, out, pin=Pin()):
    verify_metadata(meta, pin)
    if not archive.is_file() or archive.stat().st_size > MAX_ZIP or sha(archive) != pin.digest:
        raise ValueError("downloaded artifact SHA-256 differs from API and hardcoded digest")
    out.mkdir()  # exclusive, private runner temp directory
    with zipfile.ZipFile(archive) as z:
        files = z.infolist()
        if len(files) != len(EXPECTED_MEMBERS) or {i.filename for i in files} != EXPECTED_MEMBERS:
            raise ValueError("artifact envelope member list changed")
        for member in files:
            mode = (member.external_attr >> 16) & 0xFFFF
            limit = MAX_ZIP if member.filename == PACKAGE else MAX_TEXT
            if (member.is_dir() or member.flag_bits & 1 or member.file_size > limit
                    or stat.S_IFMT(mode) not in (0, stat.S_IFREG)):
                raise ValueError("unexpected envelope file type/size")
            target = out / (OLD_QA if member.filename == QA else member.filename)
            with z.open(member) as f, target.open("xb") as dst:
                shutil.copyfileobj(f, dst)
    validate_package_hash(out)
    old = (out / OLD_QA).read_text(encoding="utf-8")
    if not all(marker in old for marker in REQUIRED_PRIOR):
        raise ValueError("prior build, host, Metal, package, and runtime failure evidence missing")
    safe_inner_zip(out / PACKAGE)
    return sha(out / PACKAGE)

def validate_package_hash(out):
    contents = (out / SUMS).read_text(encoding="ascii")
    match = re.fullmatch(r"([0-9a-f]{64}) [ *]" + re.escape(PACKAGE) + r"\n?", contents)
    if not match or sha(out / PACKAGE) != match[1]:
        raise ValueError("inner product ZIP does not match original SHA256SUMS")
    return match[1]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("metadata", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if sys.platform != "darwin" or subprocess.check_output(["uname", "-m"], text=True).strip() != "x86_64":
        parser.error("this must run on the native Intel macOS runner")
    check_fixture_tree(Path(__file__).resolve().parents[2])
    digest = validate_outer(args.archive, json.loads(args.metadata.read_text(encoding="utf-8")), args.output)
    unpack = args.output / "unpacked"
    unpack.mkdir()
    subprocess.run(["/usr/bin/ditto", "-x", "-k", str(args.output / PACKAGE), str(unpack)], check=True, timeout=120)
    app = unpack / "VoidEye.app"
    verify_signed_bundle(app, "x86_64")
    print("PINNED INTEL PRODUCT VERIFIED:", digest, flush=True)

if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, zipfile.BadZipFile, subprocess.SubprocessError) as err:
        print("Intel artifact validation failed:", err, file=sys.stderr)
        sys.exit(1)
