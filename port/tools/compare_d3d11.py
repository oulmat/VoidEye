"""Offline pixel parity: render original SM5 HLSL using exact uniforms of a portable WGPU run.

Windows only, Pillow required. No runtime, desktop capture, snapshots from personal windows or network.
Usage: python port/tools/compare_d3d11.py WITNESS_DIRECTORY NEW_REPORT_DIRECTORY [--warp]
"""
import argparse
import ctypes as C
import hashlib
import json
import os
from pathlib import Path
import struct
import sys
from PIL import Image, ImageChops, ImageStat, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/"scripts"))
from graphics_render import Device, Buf, Mapped, U, P, V, S, HR, check, call, release

ORDER = ["Original","Crimson","Terminal","Void","Corrupted","Abyss","Lacuna","Noctiluca","Rubric","Vesper"]
POSES = ["Center-Native","Side-Ascii","Stress-Braille"]
# Tolerance, not a byte-golden: SM5 and SPIR-V math optimizers may vary near noise thresholds.
# Compare the EYE region; unlike a full-screen mean, this cannot pass simply because most pixels are black.
TOL = {"foreground_rgb_mae":12., "lowfreq_foreground_rgb_mae":7., "coverage_iou":.80}
def sha(b): return hashlib.sha256(b).hexdigest()


class Native(Device):
    def __init__(self,w,h,warp):
        super().__init__(w,h,warp)
        self.buffers=[self.cb]
        for slot,size in [(1,80),(2,64544)]:
            cb=self.make(3,(P(Buf),V),C.byref(Buf(size,0,4,0,0,0)),None)
            self.cmd(16,(U,U,P(V)),slot,1,C.byref(cb))
            self.buffers.append(cb)

    def shaders(self,src):
        # Match src/compiler.rs exactly, including strict SM5 math/source diagnostics.
        dll=C.WinDLL(str(Path(os.environ["SystemRoot"])/"System32/d3dcompiler_47.dll"))
        fn=dll.D3DCompile
        fn.restype=HR
        fn.argtypes=[V,S,C.c_char_p,V,V,C.c_char_p,C.c_char_p,U,U,P(V),P(V)]
        for create,entry,profile,setter in [(12,b"VSMain",b"vs_5_0",11),(15,b"PSMain",b"ps_5_0",9)]:
            code,log=V(),V()
            hr=fn(src,len(src),b"eye.hlsl",None,None,entry,profile,(1<<11)|(1<<15),0,C.byref(code),C.byref(log))
            detail=""
            if log:
                detail=C.string_at(call(log,3,V,()),call(log,4,S,())).decode(errors="replace").rstrip("\0")
                release(log)
            check(hr,"D3DCompile "+profile.decode()+" "+detail)
            try:
                ptr=call(code,3,V,()); size=call(code,4,S,())
                shader=self.make(create,(V,S,V),ptr,size,None)
                self.cmd(setter,(V,V,U),shader,None,0)
            finally: release(code)

    def image(self,uniforms):
        for cb,raw in zip(self.buffers,uniforms):
            self.cmd(48,(V,U,V,V,U,U),cb,0,None,raw,0,0)
        self.cmd(13,(U,U),3,0)
        self.cmd(47,(V,V),self.stage,self.dst)
        m=Mapped()
        check(call(self.c,14,HR,(V,U,U,U,P(Mapped)),self.stage,0,1,0,C.byref(m)),"D3D11 readback")
        try:
            raw=C.string_at(m.data,m.pitch*self.h)
            return Image.frombytes("RGBA",(self.w,self.h),raw,"raw","RGBA",m.pitch)
        finally:
            self.cmd(15,(V,U),self.stage,0)


def peak(im):
    r,g,b=im.split()
    return ImageChops.lighter(r,ImageChops.lighter(g,b)).point(lambda c:255 if c>8 else 0)

def metrics(a,b):
    # The union mask catches missing/extra pixels; a separate mask IoU catches shape drift.
    aa,bb=peak(a),peak(b)
    union=ImageChops.lighter(aa,bb)
    if not union.getbbox(): raise ValueError("both frames black")
    iou=(ImageChops.darker(aa,bb).histogram()[255]/union.histogram()[255])
    delta=ImageChops.difference(a,b)
    mae=sum(ImageStat.Stat(delta,mask=union).mean)/3
    size=(max(1,a.width//4),max(1,a.height//4))
    a4,b4=(i.resize(size,Image.Resampling.BOX) for i in [a,b])
    mask=ImageChops.lighter(peak(a4),peak(b4))
    lf=sum(ImageStat.Stat(ImageChops.difference(a4,b4),mask=mask).mean)/3
    return {"foreground_rgb_mae":round(mae,4),"lowfreq_foreground_rgb_mae":round(lf,4),"coverage_iou":round(iou,5)}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("witness",type=Path)
    parser.add_argument("output",type=Path)
    parser.add_argument("--warp",action="store_true",help="force software original comparator")
    args=parser.parse_args()
    args.output.mkdir(exist_ok=False)
    report={"type":"HLSL SM5 D3D11 vs portable WGPU, identical inputs", "thresholds":TOL,"frames":[]}
    overview=Image.new("RGB",(1048,5*172+38),(17,19,23))
    labels=ImageDraw.Draw(overview)
    labels.text((10,10),"VoidEye pixel parity  |  each pair: Windows D3D11 / portable GPU  |  actual 256 x 144 frames",fill=(215,222,230))
    dev=None
    try:
        # Keep each shader on D3D11 across poses, preventing compilation per frame.
        last=None
        for idx,name in enumerate(ORDER):
            source="shaders/eye.hlsl" if idx<6 else f"eye-pack-examples/{name.lower()}/eye.hlsl"
            for pose in POSES:
                key=f"{idx:02}-{pose}"
                read=lambda ext: (args.witness/f"{key}.{ext}").read_bytes()
                ub=[read(f"b{i}") for i in range(3)]
                assert list(map(len,ub))==[112,80,64544],"invalid uniform byte counts"
                w,h=map(int,struct.unpack_from("<ff",ub[0]))
                assert (w,h)==(256,144),"mismatched self-test resolution"
                r=list(map(int,read("rect").decode().split()))
                x,y,sw,sh=r
                assert len(r)==4 and x>=0 and y>=0 and sw>=0 and sh>=0 and x+sw<=w and y+sh<=h
                if dev is None:
                    dev=Native(w,h,args.warp)
                    report["d3d11_driver"]=dev.driver
                if source!=last:
                    dev.shaders((ROOT/source).read_bytes());last=source
                d3d=dev.image(ub)
                # Equivalent for texture-free, no-blend/no-depth shaders: opaque clear + scissored draw.
                clipped=Image.new("RGBA",(w,h),(0,0,0,255))
                clipped.paste(d3d.crop((x,y,x+sw,y+sh)),(x,y))
                rgba=read("rgba")
                assert len(rgba)==w*h*4
                actual=Image.frombytes("RGBA",(w,h),rgba)
                assert actual.getchannel("A").getextrema()==(255,255) and clipped.getchannel("A").getextrema()==(255,255)
                expected,a=clipped.convert("RGB"),actual.convert("RGB")
                m=metrics(expected,a)
                ok=(m["foreground_rgb_mae"] <=TOL["foreground_rgb_mae"] and m["lowfreq_foreground_rgb_mae"]<=TOL["lowfreq_foreground_rgb_mae"] and m["coverage_iou"]>=TOL["coverage_iou"])
                delta=ImageChops.difference(expected,a)
                strip=Image.new("RGB",(3*w,h));strip.paste(expected);strip.paste(a,(w,0));strip.paste(delta.point(lambda c:min(255,6*c)),(2*w,0))
                strip.save(args.output/f"{key}.png")
                if pose=="Center-Native":
                    ox=8+(idx%2)*520; oy=40+(idx//2)*172
                    labels.text((ox,oy),name,fill=(147,207,215))
                    overview.paste(expected,(ox,oy+18)); overview.paste(a,(ox+w+2,oy+18))
                row=dict(key=key,look=name,source=source,rect=r,match=ok,**m,
                         d3d_sha256=sha(clipped.tobytes()),wgpu_sha256=sha(rgba))
                report["frames"].append(row)
                print(f"{key:23} {name:10} {'PASS' if ok else 'MISMATCH'} {m}",flush=True)
    finally:
        if dev is not None: dev.done()
        (args.output/"comparison.json").write_text(json.dumps(report,indent=2)+"\n","utf-8")
    overview.save(args.output/"comparison-overview.jpg",quality=95,subsampling=0)
    n=sum(row["match"] for row in report["frames"])
    print(f"{n}/30 Windows baseline parity; each PNG = D3D11 | portable | absolute difference x6")
    return n==30


if __name__=="__main__": sys.exit(0 if main() else 1)
