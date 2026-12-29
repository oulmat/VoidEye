"""Offline developer tool: rebuild or verify the exact five authored VoidEye programs.

No network, package install, shader text substitution or implicit compiler discovery.
Run python port/tools/shaders.py verify. See port/docs/SHADERS.md to rebuild.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "port/app/shaders"
MANIFEST = OUT / "manifest.json"
SOURCES = {"classic": "shaders/eye.hlsl", **{
    key: f"eye-pack-examples/{key}/eye.hlsl" for key in ("lacuna","noctiluca","rubric","vesper")
}}
VERSION = "1.10.2611.19"
FLAGS = ["-spirv", "-fspv-target-env=vulkan1.1", "-HV", "2018", "-O3"]
STAGES = {"vs": ("vs_6_0", "VSMain", 0), "ps": ("ps_6_0", "PSMain", 4)}
OFFSETS = {0: list(range(0,112,16)), 1: list(range(0,80,16)), 2: [0,16,32,22560,45088,53280]}
SIZES = {0:112,1:80,2:64544}
sha = lambda b: hashlib.sha256(b).hexdigest()


def require(value, msg):
    if not value:
        raise ValueError(msg)


def reflect(blob, key, stage):
    """Reflect typed SPIR-V, including uniform member offsets, array strides and lengths."""
    require(len(blob) >= 20 and len(blob) % 4 == 0, "truncated SPIR-V")
    words = struct.unpack(f"<{len(blob)//4}I", blob)
    require(words[:2] == (0x07230203,0x00010300), "expected SPIR-V 1.3 (Vulkan 1.1)")
    types, constants, d, md, variables, entry, modes, capabilities = {}, {}, {}, {}, [], [], set(), set()
    instructions = []
    i = 5
    while i < len(words):
        inst = words[i]
        n, op = inst >> 16, inst & 65535
        require(0 < n <= len(words)-i, "invalid SPIR-V instruction length")
        args = words[i+1:i+n]
        instructions.append((op,args))
        if op == 15:
            name = struct.pack(f"<{len(args)-2}I", *args[2:]).split(b"\0",1)[0].decode("utf-8")
            entry.append((args[0],args[1],name))
        elif op == 16:
            modes.add((args[0],args[1]))
        elif op == 17:
            capabilities.add(args[0])
        elif op in (21,22,23,28,30,32):
            types[args[0]] = (op,args[1:])
        elif op == 43:
            constants[args[1]]=args[2]
        elif op == 59:
            variables.append(args)
        elif op == 71:
            d[(args[0],args[1])] = args[2:]
        elif op == 72:
            md[(args[0],args[1],args[2])] = args[3:]
        i += n
    _, entry_name, execution_model = STAGES[stage]
    require(len(entry)==1 and (entry[0][0],entry[0][2])==(execution_model,entry_name), "wrong shader entry")
    require(capabilities=={1}, f"unexpected device features: {capabilities}")
    if stage=="ps":
        require((entry[0][1],7) in modes, "missing OriginUpperLeft")
    def scalar_vector_size(type_id):
        op,args = types[type_id]
        require(op==23 and args[1]==4, "uniform member must contain four components")
        op2,args2 = types[args[0]]
        require(op2 in (21,22) and args2[0]==32, "uniform element must be u32/f32")
        require(op2!=21 or args2[1]==0, "particle index arrays must be unsigned")
        return (16,op2==22)
    result = {}
    frame_var = None
    for pointer_type,var,storage,*_ in variables:
        require(storage in (1,2,3,7), "unexpected shared or persistent shader state")
        if storage!=2:  # Uniform
            require((var,33) not in d, "unexpected non-uniform resource binding")
            continue
        require(d.get((var,34))==(0,) and (var,33) in d, "invalid set/binding")
        binding, = d[(var,33)]
        if binding==0: frame_var=var
        require(binding in SIZES and binding not in result, "invalid/duplicate uniform block")
        ptr,pa = types[pointer_type]
        require(ptr==32 and pa[0]==2, "uniform pointer type")
        sid=pa[1]
        op,members=types[sid]
        require(op==30 and (sid,2) in d, "uniform is not a Block")
        offsets=[md[(sid,j,35)][0] for j in range(len(members))]
        require(offsets==OFFSETS[binding], f"b{binding} offsets {offsets}")
        end=0
        for j,(offset,typ) in enumerate(zip(offsets,members)):
            op,ta=types[typ]
            if op==28:
                elem,count=ta
                size,is_float=scalar_vector_size(elem)
                expected_count={2:1408,3:1408,4:512,5:704}.get(j)
                require(binding==2 and constants[count]==expected_count and is_float==(j<4), "wrong particle array")
                require(d.get((typ,6))==(size,), "wrong uniform array stride")
                size *= constants[count]
            else:
                size,is_float=scalar_vector_size(typ)
                require(is_float and (binding!=2 or j<2), "expected float4 uniform")
            require(offset==end, "hidden uniform gap")
            end=offset+size
        require(end==SIZES[binding], f"b{binding} span {end}")
        result[binding]=end
    expected=set() if stage=="vs" else ({0,1,2} if key=="classic" else {0,1})
    require(set(result)==expected,f"expected bindings {expected}, found {result}")
    if key=="classic" and stage=="ps":
        # Verify initializers execute in PSMain for every pixel, BEFORE any branch.
        start=next(i for i,(op,a) in enumerate(instructions) if op==54 and a[1]==entry[0][1])
        pointers,fields={},set()
        for op,a in instructions[start+1:]:
            if op in (56,249,250,251): break
            if op==65 and len(a)==4 and a[2]==frame_var: pointers[a[1]]=constants.get(a[3])
            if op==61 and a[2] in pointers: fields.add(pointers[a[2]])
        require({2,3,6} <= fields, "motion/clock/shape were not initialized from b0 in PS entry")
    return {"entry":entry_name,"bytes":len(blob),"set0_bytes":{str(k):v for k,v in sorted(result.items())},"sha256":sha(blob)}


def manifest_for(folder):
    built = {}
    for key,source in SOURCES.items():
        # Checkout EOL conversions do not change authored HLSL semantics.
        normalized=(ROOT/source).read_bytes().replace(b"\r\n",b"\n")
        built[key]={"source":source,"source_lf_sha256":sha(normalized),**{
            stage:reflect((folder/f"{key}.{stage}.spv").read_bytes(),key,stage)
            for stage in STAGES
        }}
    return {"schema":1,"dxc_version":VERSION,"dxc_tag":"v1.10.2611",
            "windows_archive_sha256":"c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113",
            "linux_archive_sha256":"71ee050836a94a9086dd8dfae37c7aa82e7bec55743f4601c3c38d6fb648f005",
            "flags":FLAGS,"shader_model":"6_0","programs":built}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action",choices=("build","verify","reproduce"))
    parser.add_argument("--dxc",type=Path,help="explicit trusted DXC binary (not needed for verify)")
    args=parser.parse_args()
    if args.action=="verify":
        require(manifest_for(OUT)==json.loads(MANIFEST.read_text("utf-8")), "source, artifact, or manifest differs: rebuild and review")
    else:
        require(args.dxc is not None, "pass an explicit official DXC path")
        dxc=args.dxc.resolve(strict=True)
        version=subprocess.run([str(dxc),"--version"],capture_output=True,check=True,text=True)
        require(VERSION in version.stdout+version.stderr or "b6a4228f" in version.stdout+version.stderr, "DXC version differs from pin")
        with tempfile.TemporaryDirectory() as tmp:
            dest=Path(tmp)
            for key,source in SOURCES.items():
                for stage,(profile,entry,_) in STAGES.items():
                    subprocess.run([str(dxc),*FLAGS,"-T",profile,"-E",entry,"-Fo",str(dest/f"{key}.{stage}.spv"),source],cwd=ROOT,check=True)
            generated=manifest_for(dest)
            if args.action=="reproduce":
                require(generated==manifest_for(OUT)==json.loads(MANIFEST.read_text("utf-8")), "recompilation differs")
            else:
                # Stage + reflect everything before touching any existing checked-in artifact.
                OUT.mkdir(parents=True,exist_ok=True)
                for path in sorted(dest.glob("*.spv")):
                    (OUT/path.name).write_bytes(path.read_bytes())
                with MANIFEST.open("w",encoding="utf-8",newline="\n") as f:
                    json.dump(generated,f,sort_keys=True,indent=2)
                    f.write("\n")
    print(f"{args.action}: five HLSL sources, ten SPIR-V 1.3 modules, b0/b1/b2=112/80/64544 verified")


if __name__=="__main__":
    try:
        main()
    except (OSError,ValueError,KeyError,subprocess.CalledProcessError) as error:
        print(f"shader check FAILED: {error}",file=sys.stderr)
        sys.exit(1)
