#!/usr/bin/env python3
"""Collect bundled license/notice texts from the locked Cargo graph, not network."""
import pathlib
import re
import subprocess
import json
import hashlib

PORT = pathlib.Path(__file__).resolve().parents[1]
META = subprocess.run(
    ["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
     "--manifest-path", str(PORT / "app" / "Cargo.toml")],
    check=True, stdout=subprocess.PIPE,
)
packages = json.loads(META.stdout)["packages"]
files = {}
rows = []
for p in sorted(packages, key=lambda x: (x["name"], x["version"])):
    if not p.get("source"):
        continue  # VoidEye and its own core: root MIT license.
    base = pathlib.Path(p["manifest_path"]).resolve().parent
    choices = set()
    license_file = p.get("license_file")
    if license_file:
        candidate = (base / license_file).resolve()
        if candidate.is_relative_to(base) and candidate.is_file():
            choices.add(candidate)
    for path in base.rglob("*"):
        if not path.is_file() or path.suffix.lower() not in ("", ".md", ".txt", ".html", ".apache", ".mit", ".rst", ".unicode", ".bsd"):
            continue
        name = path.name.lower()
        if re.search(r"licen[cs]e|copyright|notice|copying|unlicense|^ofl\.|^ufl\.", name):
            choices.add(path.resolve())
        if p["name"] == "epaint_default_fonts" and name.endswith(".txt"):
            choices.add(path.resolve())
    lines = []
    for path in sorted(choices):
        if not path.is_relative_to(base) or path.stat().st_size>8*1024*1024:
            continue
        content = path.read_bytes()
        if b"\0" in content:
            continue
        digest = hashlib.sha256(content).hexdigest()
        if digest not in files:
            files[digest] = content.decode("utf-8-sig", errors="replace")
        lines.append(f"  {path.relative_to(base).as_posix()} -> {digest}")
    if not lines:
        lines.append("  No separate notice text located in packaged crate. See upstream manifest/source.")
    rows.append(f'{p["name"]} {p["version"]} | SPDX metadata: {p.get("license") or "not declared"} | {p.get("repository") or "crates.io"}\n'+"\n".join(lines))
out = PORT / "THIRD_PARTY_PORT_NOTICES.txt"
intro = ("VoidEye portable build: notices from locked Cargo dependency graph.\n"
         "Includes dependencies for multiple targets; declaration comes from the crates' own manifests.\n"
         "Texts are indexed by SHA-256 to avoid repetition. This is a notice inventory, not a legal audit.\n"
         "VoidEye itself is under MIT (root LICENSE); Rust library copyright is provided separately.\n\n")
body = intro + "\n\n".join(rows) + "\n\n===== LICENSE TEXTS =====\n"
for digest, content in sorted(files.items()):
    body += "\n===== " + digest + " =====\n" + content + "\n"
out.write_text(body, encoding="utf-8", newline="\n")
print(f"{len(rows)} dependency packages; {len(files)} distinct license/notice texts; {out.stat().st_size} bytes")
