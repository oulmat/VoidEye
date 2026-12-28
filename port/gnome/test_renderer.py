"""Exercise the actual Linux Start-Wallpaper binary path with an isolated mock Shell peer.
No desktop capture, compositor manipulation, or installation. Not a GNOME Shell integration test.
Usage: python3 test_renderer.py /absolute/path/to/voideye-port
"""
import argparse
import os
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import time

def recv_exact(s, length):
    data = bytearray()
    while len(data) < length:
        chunk = s.recv(length-len(data))
        if not chunk: raise AssertionError('renderer disconnected')
        data.extend(chunk)
    return bytes(data)

def run(binary):
    with tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp); cfg=root/'config';cfg.mkdir()
        env={**os.environ,'XDG_RUNTIME_DIR':tmp,'XDG_CURRENT_DESKTOP':'ubuntu:GNOME','XDG_SESSION_TYPE':'wayland','VOIDEYE_CONTROL_PIPE':'1'}
        env.pop('WAYLAND_DISPLAY',None)
        args=[str(binary),'--wallpaper','--config-dir',str(cfg)]
        empty=subprocess.run(args,env=env,capture_output=True,timeout=10)
        assert empty.returncode and b'Desktop Bridge' in empty.stderr,empty.stderr
        with socket.socket(socket.AF_UNIX) as server:
            server.bind(str(root/'voideye-gnome-v1.sock'));server.listen(1);server.settimeout(15)
            with subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=env) as process:
                try:
                    conn,_=server.accept()
                    with conn:
                        conn.settimeout(75)
                        frames=[]
                        for x,y,down,fullscreen in [(64,36,0,0),(5,5,0,0),(123,66,1,0),(123,66,0,0)]:
                            conn.sendall(struct.pack('<4sHHhhB3x',b'VEQ1',128,72,x,y,down | (fullscreen<<1)))
                            magic,w,h,n,delay,state=struct.unpack('<4sHHIHH',recv_exact(conn,16))
                            assert magic==b'VER1' and state==0 and (w,h)==(128,72) and n==4*w*h and 40<=delay<=1000
                            frame=recv_exact(conn,n);assert any(frame[0::4]); assert all(v==255 for v in frame[3::4])
                            frames.append(frame);time.sleep(delay/1000)
                        assert len(set(frames))>1,'unchanging eye frames'
                        process.stdin.close()
                        assert process.wait(timeout=8)==0,process.stderr.read()
                except Exception as cause:
                    if process.poll() is None:
                        if not process.stdin.closed: process.stdin.close()
                        try: process.wait(timeout=2)
                        except subprocess.TimeoutExpired: process.kill(); process.wait()
                    stderr = process.stderr.read().decode(errors='replace')[-3000:]
                    raise AssertionError(f"{cause}; child exit={process.returncode}; stderr={stderr}") from cause
                finally:
                    if process.poll() is None: process.kill()
            with subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=env) as process:
                try:
                    conn,_=server.accept()
                    with conn: conn.sendall(b'x'*16)
                    assert process.wait(timeout=10)!=0 and b'Invalid VoidEye frame request' in process.stderr.read()
                except Exception as cause:
                    if process.poll() is None:
                        if not process.stdin.closed: process.stdin.close()
                        try: process.wait(timeout=2)
                        except subprocess.TimeoutExpired: process.kill(); process.wait()
                    stderr = process.stderr.read().decode(errors='replace')[-3000:]
                    raise AssertionError(f"{cause}; child exit={process.returncode}; stderr={stderr}") from cause
                finally:
                    if process.poll() is None: process.kill()
    print('PASS: missing bridge, normal Start path, 4 real RGBA frames, changing output, controller EOF, malformed request')

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('binary',type=Path);run(p.parse_args().binary.resolve())
