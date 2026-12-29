#!/usr/bin/env python3
"""Run the actual GPU wallpaper on a private pre-existing headless Sway compositor.
No host monitor is captured. Launch my nested compositor yourself and pass its private
WAYLAND_DISPLAY, SWAYSOCK and XDG_RUNTIME_DIR, plus --isolated, explicitly."""
import argparse, json, os, re, socket, struct, subprocess, tempfile, time
from pathlib import Path

def main():
    a=argparse.ArgumentParser()
    a.add_argument("binary",type=Path)
    a.add_argument("--isolated",action="store_true",required=True)
    opt=a.parse_args()
    # The IPC check and screenshot must describe the *same* private compositor.
    runtime=Path(os.environ['XDG_RUNTIME_DIR'])
    wayland=runtime/Path(os.environ['WAYLAND_DISPLAY'])
    def peer(path):
        with socket.socket(socket.AF_UNIX) as s:
            s.connect(str(path));return struct.unpack('3i',s.getsockopt(socket.SOL_SOCKET,socket.SO_PEERCRED,12))[:2]
    ipc=peer(os.environ['SWAYSOCK'])
    if ipc!=peer(wayland) or ipc[0]<=0 or ipc[1]!=os.getuid():
        raise SystemExit('REFUSED: Wayland and Sway IPC do not identify the same owned headless compositor')
    outputs=json.loads(subprocess.check_output(["swaymsg","-r","-t","get_outputs"]))
    if not outputs or any(not o["name"].startswith("HEADLESS-") for o in outputs):
        raise SystemExit("REFUSED: expected exclusively HEADLESS-* virtual outputs")
    env=dict(os.environ,VOIDEYE_WLR_BACKGROUND="1",WAYLAND_DEBUG="client",VOIDEYE_CONTROL_PIPE="1")
    with tempfile.TemporaryDirectory() as d:
        path=Path(d)/"client.log"
        with path.open("wb") as log:
            proc=subprocess.Popen([str(opt.binary.resolve()),"--wallpaper","--config-dir",d],
                env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=log)
            try:
                # A nonblack authored eye must actually reach the compositor. PPM avoids codecs.
                deadline=time.monotonic()+35
                seen=False
                while time.monotonic()<deadline and proc.poll() is None:
                    time.sleep(.6)
                    raw=subprocess.check_output(["grim","-o",outputs[0]["name"],"-t","ppm","-"])
                    m=re.match(rb"P6\s+(\d+)\s+(\d+)\s+255\s",raw)
                    if not m: raise ValueError("Invalid nested screenshot")
                    pixels=raw[m.end():]; w,h=map(int,m.groups())
                    # Not a static grey desktop: require a substantial sample of strongly red eye pixels.
                    if len(pixels)==3*w*h and sum(r>75 and r>2*g and r>2*b for r,g,b in zip(pixels[::9],pixels[1::9],pixels[2::9]))>max(12,w*h//5000):
                        seen=True;break
                if not seen: raise RuntimeError("No visible authored eye in headless compositor")
                proc.stdin.close();proc.wait(timeout=6)
                result=proc.stdout.read().decode()
                if proc.returncode or not re.search(r"presented frames=[1-9]\d*",result):
                    raise AssertionError((proc.returncode,result))
            finally:
                if proc.poll() is None:proc.kill();proc.wait()
        log=path.read_text(errors="replace")
        for must in ("get_layer_surface(", "set_input_region(", "set_keyboard_interactivity(0)", "ack_configure(", ".frame("):
            if must not in log:raise AssertionError(must)
        if 'voideye-background' not in log or re.search(r"\.get_(pointer|keyboard|touch|xdg_surface)\(",log):
            raise AssertionError("Unexpected Wayland role or input request")
        if not re.search(r'get_layer_surface\([^\n]*?, 0, "voideye-background"\)',log):
            raise AssertionError("The wallpaper was not placed on BACKGROUND")
        if re.search(r'set_input_region\(nil\)|wl_region[^\n]*?\.add\(',log):
            raise AssertionError("Background must not register an active input region")
        print("PASS: real eye reached headless output; background role, input passthrough, frame callback and parent EOF verified.")
if __name__=="__main__":main()
