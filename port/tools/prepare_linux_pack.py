"""Prepare one trusted VoidEye HLSL eye pack for Linux/macOS. Author tool, never run by VoidEye. Historical script name retained."""
import argparse
import json
import os
from pathlib import Path
import re
import stat
import struct
import subprocess
import sys
import tempfile

LIMIT = 256 * 1024
RESERVED = {"lacuna", "noctiluca", "rubric", "vesper"}
ID = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
DEVICE = re.compile(r"(con|prn|aux|nul|com[1-9]|lpt[1-9])\Z", re.I)


def require(ok, msg):
    if not ok:
        raise ValueError(msg)


def regular(file, limit):
    st = file.lstat()
    require(stat.S_ISREG(st.st_mode) and not file.is_symlink() and st.st_nlink == 1
            and 0 < st.st_size <= limit, f"Not a bounded ordinary single-link file: {file.name}")
    with file.open("rb") as stream:
        out = stream.read(limit + 1)
    require(0 < len(out) <= limit, f"Invalid size: {file.name}")
    return out


def source(folder):
    require(folder.is_dir() and not folder.is_symlink(), "Choose a local ordinary pack folder")
    require(ID.fullmatch(folder.name) and not DEVICE.fullmatch(folder.name)
            and folder.name.lower() not in RESERVED, "Choose a non-reserved pack folder ID")
    manifest = json.loads(regular(folder/"manifest.json", 4096))
    require(isinstance(manifest, dict) and type(manifest.get("version")) is int
            and manifest["version"] == 1, "Expected manifest version 1")
    abi = manifest.get("material_abi", 1)
    require(type(abi) is int and abi in (1, 2), "Invalid material ABI")
    name = manifest.get("name")
    require(isinstance(name, str) and name.strip() and len(name) <= 64
            and not any(ord(c)<32 or 0x7f<=ord(c)<=0x9f or 0x202a<=ord(c)<=0x202e
                        or 0x2066<=ord(c)<=0x2069 for c in name), "Invalid display name")
    shader = manifest.get("shader")
    require(isinstance(shader, str) and re.fullmatch(r"[a-z0-9_-]{1,64}\.hlsl",shader,re.I|re.ASCII)
            and not DEVICE.fullmatch(shader[:-5]), "Only one local .hlsl file is allowed")
    data = regular(folder/shader, LIMIT).decode("utf-8-sig").replace("\r\n","\n")
    # DXC is an author tool only. Reject *all* directive spellings, not just
    # a naive search for '#include', before the trusted executable sees input.
    require(data.strip() and not any(x in data for x in ("\0", "#", "%:", "??=")),
            "No preprocessor directives, includes or binary data in portable pack sources")
    return abi, data.encode("utf-8")


def bounded_spv(file):
    b = regular(file, LIMIT)
    require(len(b)>=20 and len(b)%4==0, "Invalid compiler output")
    w = struct.unpack(f"<{len(b)//4}I",b)
    require(w[:2]==(0x07230203,0x00010300) and 0<w[3]<=32768 and w[4]==0, "Unexpected SPIR-V header")
    i=5
    while i<len(w):
        n,op=w[i]>>16,w[i]&65535
        require(0<n<=len(w)-i, "Invalid SPIR-V framing")
        require(op not in (28,29,57,246), "After -O3 this pack still uses loops, arrays or function calls")
        require(op!=17 or (n==2 and w[i+1]==1), "Unsupported SPIR-V capabilities")
        i+=n
    return b


def prepare(folder, compiler):
    abi, src = source(folder)
    folder=folder.resolve(strict=True)
    require(compiler.is_absolute(), "Specify an absolute path to your own trusted DXC binary")
    compiler=compiler.resolve(strict=True)
    require(compiler.is_file() and not compiler.is_relative_to(folder), "DXC must be outside the pack")
    with tempfile.TemporaryDirectory(prefix="voideye-pack-") as work:
        work=Path(work)
        hlsl=work/"source.hlsl"
        hlsl.write_bytes(src)
        stages=[]
        for profile, entry in (("vs_6_0","VSMain"),("ps_6_0","PSMain")):
            out=work/(entry+".spv")
            subprocess.run([str(compiler),"-spirv","-fspv-target-env=vulkan1.1","-HV","2018","-O3",
                            "-T",profile,"-E",entry,"-Fo",str(out),str(hlsl)],cwd=work,check=True,timeout=45)
            stages.append(bounded_spv(out))
    data=struct.pack("<8sIIII",b"VEYEPAK1",abi,len(src),len(stages[0]),len(stages[1]))+src+b"".join(stages)
    # Write only after both shader stages compiled. Atomic replacement leaves
    # the last working package on disk when parsing or compilation fails.
    name=None
    try:
        with tempfile.NamedTemporaryFile(dir=folder,prefix=".vepack-",delete=False) as tmp:
            name=Path(tmp.name)
            tmp.write(data)
        os.replace(name,folder/"portable.vpack")
    finally:
        if name is not None:
            name.unlink(missing_ok=True)
    return folder/"portable.vpack"


if __name__ == "__main__":
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("folder",type=Path)
    cli.add_argument("--dxc",required=True,type=Path,help="absolute path to your trusted DirectX Shader Compiler with SPIR-V support")
    args=cli.parse_args()
    try:
        print(prepare(args.folder,args.dxc))
    except (ValueError,OSError,subprocess.SubprocessError) as err:
        print(f"Pack preparation failed: {err}",file=sys.stderr)
        sys.exit(1)
