"""Package the public Windows release; never archive an entire development directory."""
from __future__ import annotations

import hashlib
import os
from pathlib import Path
import re
import sys
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile


ROOT = Path(__file__).resolve().parents[2]

# (archive name, repository path). Built-in looks are embedded in VoidEye.exe;
# the only loose eye here is the clean, optional Vesper example, not dist/eyes.
FILES = (
    ("VoidEye.exe", "dist/VoidEye.exe"),
    ("README.txt", "assets/PORTABLE_README.txt"),
    ("LICENSE", "LICENSE"),
    ("THIRD_PARTY_NOTICES.txt", "THIRD_PARTY_NOTICES.txt"),
    ("RUST-LIBRARY-COPYRIGHT.html", "RUST-LIBRARY-COPYRIGHT.html"),
    ("eyes/vesper/manifest.json", "eye-pack-examples/vesper/manifest.json"),
    ("eyes/vesper/eye.hlsl", "eye-pack-examples/vesper/eye.hlsl"),
)


def package(root: Path, tag: str | None = None) -> Path:
    version = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.+-]+)?", version):
        raise ValueError(f"Unexpected Cargo package version: {version!r}")
    if tag and re.match(r"^v[0-9]", tag) and tag != f"v{version}":
        raise ValueError(f"Tag {tag!r} does not match Cargo package version {version!r}")
    if (root / "dist" / "VoidEye-next.exe").exists():
        raise ValueError("Side-by-side executable found; use a clean release build")
    for _, relative in FILES:
        path = root / relative
        if not path.is_file() or path.stat().st_size == 0:
            raise ValueError(f"Missing or empty release input: {relative}")

    out = root / "dist" / "ci"
    out.mkdir(exist_ok=True)
    artifact = out / f"VoidEye-{version}-windows-x64.zip"
    checksum = out / (artifact.name + ".sha256")
    # Fail instead of overwriting an earlier ZIP/checksum. CI uses a clean checkout.
    if checksum.exists():
        raise FileExistsError(checksum)
    with ZipFile(artifact, "x", ZIP_DEFLATED, compresslevel=9) as z:
        for name, relative in FILES:
            z.write(root / relative, name)
    with ZipFile(artifact) as z:
        if z.namelist() != [name for name, _ in FILES] or z.testzip() is not None:
            raise ValueError("Invalid portable ZIP")
    with artifact.open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    with checksum.open("x", encoding="ascii", newline="\n") as f:
        f.write(f"{digest}  {artifact.name}\n")
    print(f"{artifact.name}  SHA-256 {digest}")
    return artifact


if __name__ == "__main__":
    try:
        tag = os.environ.get("GITHUB_REF_NAME") if os.environ.get("GITHUB_REF_TYPE") == "tag" else None
        package(ROOT, tag)
    except (OSError, ValueError, KeyError) as exc:
        sys.exit(f"Packaging failed: {exc}")
