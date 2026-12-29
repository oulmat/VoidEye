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
import platform
import subprocess
import sys
import tempfile
import threading
import time

COMMIT="macOS desktop: independent layer and opaque commit verified."
READY="macOS wallpaper runtime: all selected desktop outputs independently verified"
PRESENT="macOS wallpaper runtime: first verified GPU frame submitted"
INTEL_RETIRED="macOS wallpaper runtime: first verified GPU frame and fenced Metal presentation retired"
INTEL_DRAINED="VoidEye lease: Intel fenced Metal queue drained and native windows withdrawn"
INTEL_RELEASED="VoidEye lease: Intel Metal output resources released on active AppKit loop"
SETTINGS="macOS settings runtime: first UI update"
AGENT=("macOS wallpaper runtime: launch bundle=io.github.oulmat.voideye.wallpaper, "
       "LaunchServices=io.github.oulmat.voideye.wallpaper, accessory/no-activation")
LEASE_EOF="VoidEye lease: controller pipe closed"
LEASE_STOP="VoidEye lease: main loop accepted stop"
LEASE_LOOP="VoidEye lease: event loop returned"
LEASE_DROP="VoidEye lease: output teardown completed"
LEASE_MARKERS=(LEASE_EOF,LEASE_STOP,LEASE_LOOP,LEASE_DROP)
MARKERS=(COMMIT,READY,PRESENT,INTEL_RETIRED,INTEL_DRAINED,INTEL_RELEASED,SETTINGS,AGENT,*LEASE_MARKERS)

# The hosted Intel machine has repeatedly taken far longer to start the
# already-compiled GUI/Metal process. Wait for actual evidence, never turn a
# timeout into a pass. Keep the existing ARM budgets and strict lease deadline.
def startup_limits(slow_intel):
    return (30,40) if slow_intel else (10,8)


def cleanup_limits(slow_intel):
    # Test-peer failure cleanup, not the private wallpaper lease test.
    return (5,10) if slow_intel else (3,3)


class Owned:
    def __init__(self, binary, mode, cfg, lease=False, slow_intel=False):
        self.mode=mode
        self.binary=str(binary)
        self.slow_intel=slow_intel
        self.lease=lease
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
        self.lock=threading.Lock()
        self.thread=threading.Thread(target=self._read,daemon=True)
        self.thread.start()

    def _read(self):
        for line in self.proc.stderr:
            with self.lock:
                self.tail.append(line.rstrip()[:1000])
                for marker in MARKERS:
                    if marker in line:
                        self.markers.add(marker)

    def snapshot(self):
        # Reader may append during exception formatting. Capture both the
        # markers and stderr under one lock to keep the true first failure.
        with self.lock:
            return set(self.markers), list(self.tail)

    def diagnostic(self):
        markers,tail=self.snapshot()
        observed=", ".join(marker for marker in MARKERS if marker in markers)
        return (f"{self.mode} pid={self.proc.pid} ({self.binary}) "
                f"observed events: {observed or 'none'}\n"
                + ("\n".join(tail) if tail else "(no stderr lines)"))

    def alive(self):
        if self.proc.poll() is not None:
            self.thread.join(1)
            raise RuntimeError(f"child unexpectedly exited {self.proc.returncode}\n" + self.diagnostic())

    def wait_marker(self, marker, seconds, peer=None):
        deadline=time.monotonic()+seconds
        while marker not in self.snapshot()[0]:
            self.alive()
            if peer:
                peer.alive()
            if time.monotonic()>=deadline:
                raise RuntimeError(f"native child did not report {marker!r} within {seconds}s\n" + self.diagnostic())
            time.sleep(.025)
        self.alive()
        if peer:
            peer.alive()

    def close_lease(self):
        if self.proc.stdin is None:
            raise RuntimeError("no owned stdin lease")
        self.proc.stdin.close()
        try:
            status=self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired as err:
            # Preserve the last native events BEFORE cleanup terminates the
            # hung test process; do not report a forced exit as a lease PASS.
            observed=", ".join(marker for marker in LEASE_MARKERS if marker in self.snapshot()[0])
            raise RuntimeError("private lease was closed but the child did not exit within 5s; "
                f"observed lease stages: {observed or 'none'}\n" + self.diagnostic()) from err
        if status!=0:
            self.thread.join(1)
            raise RuntimeError("wallpaper exited unsuccessfully after closing its private lease\n"+self.diagnostic())
        self.thread.join(1)
        markers,_=self.snapshot()
        missing=[marker for marker in LEASE_MARKERS if marker not in markers]
        if missing:
            raise RuntimeError("child exited without observed private lease teardown: "+", ".join(missing)+"\n"+self.diagnostic())

    def cleanup(self):
        # Closing/reaping our own test process is mandatory, but cleanup must
        # not retroactively transform forced termination into a lease PASS.
        term_s,kill_s=cleanup_limits(self.slow_intel)
        errors=[]
        try:
            if self.proc.stdin and not self.proc.stdin.closed:
                try:
                    self.proc.stdin.close()
                except OSError as err:
                    errors.append(f"pipe close: {err}")
            if self.proc.poll() is None:
                try:
                    self.proc.terminate()
                except ProcessLookupError:
                    pass
                except OSError as err:
                    errors.append(f"SIGTERM: {err}")
                try:
                    status=self.proc.wait(timeout=term_s)
                    print(f"Cleanup {self.mode} pid={self.proc.pid}: reaped after SIGTERM request (status={status}).",
                          file=sys.stderr,flush=True)
                except subprocess.TimeoutExpired:
                    print(f"Cleanup {self.mode} pid={self.proc.pid}: not reaped within {term_s}s of SIGTERM; sending SIGKILL to owned child.",
                          file=sys.stderr,flush=True)
                    try:
                        self.proc.kill()
                    except ProcessLookupError:
                        pass
                    except OSError as err:
                        errors.append(f"SIGKILL: {err}")
                    try:
                        status=self.proc.wait(timeout=kill_s)
                        print(f"Cleanup {self.mode} pid={self.proc.pid}: forced exit reaped (status={status}); not a lease PASS.",
                              file=sys.stderr,flush=True)
                    except subprocess.TimeoutExpired as err:
                        errors.append(f"not reaped within {kill_s}s after SIGKILL: {err}")
        finally:
            self.thread.join(1)
        if errors:
            raise RuntimeError("owned process cleanup failed: "+"; ".join(errors)+"\n"+self.diagnostic())

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc, traceback):
        # Save both processes' native diagnostics before escalation. A
        # cleanup exception used to replace the first runtime failure (often
        # with a settings SIGKILL wait timeout on Intel), hiding its cause.
        if exc_type is not None:
            print("Primary runtime failure, before cleanup of "+self.diagnostic(),file=sys.stderr,flush=True)
        try:
            self.cleanup()
        except Exception as cleanup_error:
            print(f"SECONDARY CLEANUP FAILURE ({self.mode}): {cleanup_error}",file=sys.stderr,flush=True)
            if exc_type is None:
                # A normally successful test also requires owned-process
                # cleanup; otherwise this is a genuine failure, not PASS.
                raise
            # Preserve the exception already being propagated by the body.
        return False


def one_start(binary,cfg,peer=None,slow_intel=False):
    _,ready_seconds=startup_limits(slow_intel)
    print(f"Starting owned {binary} (verified-ready deadline {ready_seconds}s).",flush=True)
    with Owned(binary,"--wallpaper",cfg,lease=True,slow_intel=slow_intel) as wallpaper:
        wallpaper.wait_marker(READY,ready_seconds,peer=peer)
        markers,_=wallpaper.snapshot()
        if COMMIT not in markers or AGENT not in markers:
            raise RuntimeError("runtime reported readiness without distinct background bundle identity and WindowServer commit evidence\n"+wallpaper.diagnostic())
        if slow_intel:
            # The first submit marker alone is not rendering/presentation
            # completion. Require a real post-present Metal fence on Intel;
            # a permanently occluded or wedged runner fails honestly.
            wallpaper.wait_marker(INTEL_RETIRED,40,peer=peer)
            print("Intel: first verified frame and post-present Metal fence retired before Stop.",flush=True)
        # Keep ticking for a full second after native commit: checks actual
        # runtime health, not just a successful standalone AppKit test.
        until=time.monotonic()+1
        while time.monotonic()<until:
            wallpaper.alive()
            if peer:
                peer.alive()
            time.sleep(.05)
        first_frame=PRESENT in wallpaper.snapshot()[0]
        wallpaper.close_lease()
        markers,tail=wallpaper.snapshot()
        if slow_intel and not {INTEL_DRAINED,INTEL_RELEASED}.issubset(markers):
            raise RuntimeError("Intel child exited without the real final Metal fence/withdrawal and active-AppKit release evidence\n"+wallpaper.diagnostic())
    print("\n".join(tail),flush=True)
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
    slow_intel=platform.machine()=="x86_64"
    settings_seconds,_=startup_limits(slow_intel)
    with tempfile.TemporaryDirectory(prefix="voideye-start-smoke-") as directory:
        cfg=Path(directory)
        with Owned(binary,"--settings",cfg,slow_intel=slow_intel) as peer:
            peer.wait_marker(SETTINGS,settings_seconds)
            print("Settings peer reached first UI update; starting the owned wallpaper child.",flush=True)
            one_start(helper,cfg,peer,slow_intel) # same nested executable settings Start uses
            one_start(helper,cfg,peer,slow_intel)
            one_start(binary,cfg,peer,slow_intel) # direct outer CLI delegates to that same agent
            peer.alive()
    print("PASS: distinct packaged agent, settings peer, two direct Start/Stop cycles plus outer CLI delegation.",flush=True)


if __name__=="__main__":
    try:
        main()
    except (OSError,ValueError,RuntimeError,subprocess.SubprocessError) as err:
        print(f"FAIL: packaged runtime Start/Stop smoke: {err}",file=sys.stderr)
        sys.exit(1)
