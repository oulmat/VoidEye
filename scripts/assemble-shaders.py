#!/usr/bin/env python3
"""Assemble the standalone classic shader. Shader consumers do not run this tool."""

import argparse
import os
from pathlib import Path
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
PARTS = ROOT / "shaders" / "parts"
OUTPUT = ROOT / "shaders" / "eye.hlsl"


def assemble():
    # Explicit order preserves HLSL declaration order, and avoids silent changes when
    # an editor creates a backup. Every .hlsl source in parts must be accounted for.
    names = (PARTS / "order.txt").read_text(encoding="utf-8").splitlines()
    if not names or len(set(names)) != len(names):
        raise ValueError("order.txt must contain a non-empty list with no duplicates")
    candidates = {p.name for p in PARTS.glob("*.hlsl") if p.is_file()}
    absent = set(names) - candidates
    unlisted = candidates - set(names)
    if absent or unlisted:
        raise ValueError(f"order.txt mismatch; missing: {sorted(absent)}, unlisted: {sorted(unlisted)}")
    return b"".join((PARTS / name).read_bytes() for name in names)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare without writing; return 1 if out of date")
    args = parser.parse_args()
    assembled = assemble()
    actual = OUTPUT.read_bytes() if OUTPUT.exists() else None
    if actual == assembled:
        print("OK: shaders/eye.hlsl matches its source fragments.")
        return 0
    if args.check:
        print("Stale or missing shaders/eye.hlsl; run python scripts/assemble-shaders.py and commit the result.", file=sys.stderr)
        return 1
    # Replace atomically, so a concurrent build cannot read a half-written shader.
    tmp = tempfile.NamedTemporaryFile(dir=OUTPUT.parent, delete=False)
    path = Path(tmp.name)
    try:
        with tmp:
            tmp.write(assembled)
        os.replace(path, OUTPUT)
    finally:
        if path.exists():
            path.unlink()
    print("Updated shaders/eye.hlsl.")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError) as error:
        sys.exit(f"Shader assembly failed: {error}")
