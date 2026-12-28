#!/usr/bin/env python3
"""Native macOS packaged Start/Stop smoke. Uses only owned test processes.

A settings peer is launched with a disposable config, then a wallpaper child
with the same private stdin lease used by settings/children.rs. A second Start
checks teardown/relaunch. No system preferences, UI clicks or global process kills.
"""
from collections import deque
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time

COMMIT="macOS desktop: independent layer and opaque commit verified."
READY="macOS wallpaper runtime: all selected desktop outputs independently verified"
PRESENT="macOS wallpaper runtime: first verified GPU frame submitted"
SETTINGS="macOS settings runtime: first UI update"
AGENT=("macOS wallpaper runtime: launch bundle=io.github.oulmat.voideye.wallpaper, "
       "LaunchServices=io.github.oulmat.voideye.wallpaper, accessory/no-activation")
LEASE_EOF="VoidEye lease: controller pipe closed"
LEASE_STOP="VoidEye lease: main loop accepted stop"
LEASE_LOOP="VoidEye lease: event loop returned"
LEASE_DROP="VoidEye lease: output teardown completed"
LEASE_MARKERS=(LEASE_EOF,LEASE_STOP,LEASE_LOOP,LEASE_DROP)

class Owned:
    def __init__(self, binary, mode, cfg, lease=False):
        env=os.environ.copy()
        env.pop("VOIDEYE_CONTROL_PIPE",None)
        args=[str(binary),mode,"--config-dir",str(cfg)]
        if lease:
            env["VOIDEYE_CONTROL_PIPE"]="1"
            # Match the real settings Start command exactly. Lease-only
            # shutdown has its own strict timeout and is not a timed-render
            # smoke: it may be valid with an occluded desktop and no frame.
        self.proc=subprocess.Popen(args,stdin=subprocess.PIPE if lease else subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,env=env,text=True,errors="replace")
        self.tail=deque(maxlen=80)
        self.markers=set()
        self.thread=threading.Thread(target=self._read,daemon=True)
        self.thread.start()

    def _read(self):
        for line in self.proc.stderr:
            self.tail.append(line.rstrip()[:1000])
            for marker in (COMMIT,READY,PRESENT,SETTINGS,AGENT,*LEASE_MARKERS):
                if marker in line:
                    self.markers.add(marker)

    def alive(self):
        if self.proc.poll() is not None:
            self.thread.join(1)
            raise RuntimeError(f"child unexpectedly exited {self.proc.returncode}\n" + "\n".join(self.tail))

    def wait_marker(self, marker, seconds):
        deadline=time.monotonic()+seconds
        while marker not in self.markers:
            self.alive()
            if time.monotonic()>=deadline:
                raise RuntimeError(f"native child did not report {marker!r}\n" + "\n".join(self.tail))
            time.sleep(.025)
        self.alive()

    def close_lease(self):
        if self.proc.stdin is None:
            raise RuntimeError("no owned stdin lease")
        self.proc.stdin.close()
        try:
            status=self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired as err:
            # Preserve the last native events BEFORE cleanup terminates the
            # hung test process; do not report a forced exit as a lease PASS.
            observed=", ".join(marker for marker in LEASE_MARKERS if marker in self.markers)
            raise RuntimeError("private lease was closed but the child did not exit within 5s; "
                f"observed lease stages: {observed or 'none'}\n" + "\n".join(list(self.tail))) from err
        if status!=0:
            self.thread.join(1)
            raise RuntimeError("wallpaper exited unsuccessfully after closing its private lease\n"+"\n".join(self.tail))
        self.thread.join(1)
        missing=[marker for marker in LEASE_MARKERS if marker not in self.markers]
        if missing:
            raise RuntimeError("child exited without observed private lease teardown: "+", ".join(missing)+"\n"+"\n".join(list(self.tail)))

    def cleanup(self):
        if self.proc.stdin and not self.proc.stdin.closed:
            self.proc.stdin.close()
        if self.proc.poll() is None:
            try:
                self.proc.terminate()
            except ProcessLookupError:
                pass
            try:
                self.proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=3)
        self.thread.join(1)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.cleanup()

def one_start(binary,cfg,peer=None):
    with Owned(binary,"--wallpaper",cfg,lease=True) as wallpaper:
        wallpaper.wait_marker(READY,8)
        if COMMIT not in wallpaper.markers or AGENT not in wallpaper.markers:
            raise RuntimeError("runtime reported readiness without distinct background bundle identity and WindowServer commit evidence")
        # Keep ticking for a full second after native commit: checks actual
        # runtime health, not just a successful standalone AppKit test.
        until=time.monotonic()+1
        while time.monotonic()<until:
            wallpaper.alive()
            if peer:
                peer.alive()
            time.sleep(.05)
        first_frame=PRESENT in wallpaper.markers
        wallpaper.close_lease()
        print("\n".join(wallpaper.tail),flush=True)
        print("PASS: verified native attachment remained alive; private lease closed and the child exited 0.",
              "First GPU submission observed." if first_frame else
              "First GPU submission not observed (desktop may be occluded); no visible-render PASS claimed.",flush=True)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary",type=Path)
    args=parser.parse_args()
    if sys.platform!="darwin":
        parser.error("this requires a native macOS GUI session")
    binary=args.binary.resolve(strict=True)
    helper=binary.parents[1] / "Helpers/VoidEyeWallpaper.app/Contents/MacOS/voideye-port"
    if not helper.is_file():
        raise RuntimeError("signed packaged wallpaper helper is missing")
    with tempfile.TemporaryDirectory(prefix="voideye-start-smoke-") as directory:
        cfg=Path(directory)
        with Owned(binary,"--settings",cfg) as peer:
            peer.wait_marker(SETTINGS,10)
            print("Settings peer reached first UI update; starting the owned wallpaper child.",flush=True)
            one_start(helper,cfg,peer) # same nested executable settings Start uses
            one_start(helper,cfg,peer)
            one_start(binary,cfg,peer) # direct outer CLI delegates to that same agent
            peer.alive()
    print("PASS: distinct packaged agent, settings peer, two direct Start/Stop cycles plus outer CLI delegation.",flush=True)

if __name__=="__main__":
    try:
        main()
    except (OSError,ValueError,RuntimeError,subprocess.SubprocessError) as err:
        print(f"FAIL: packaged runtime Start/Stop smoke: {err}",file=sys.stderr)
        sys.exit(1)
