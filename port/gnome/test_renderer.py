"""Linux Vulkan wallpaper child with an isolated mock peer, never a desktop test."""
import argparse
import mmap
import os
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import time

CAPACITY = 64 * 1024 * 1024


def exact(conn, n):
    data = bytearray()
    while len(data) < n:
        part = conn.recv(n - len(data))
        if not part:
            raise AssertionError(f'EOF after {len(data)} of {n} bytes')
        data.extend(part)
    return bytes(data)


def attach(server, root):
    conn, _ = server.accept()
    conn.settimeout(75)
    hello = exact(conn, 20)
    assert hello[:4] == b'VEM3'
    path = root / ('voideye-' + hello[4:].hex() + '.frames')
    assert path.stat().st_size == CAPACITY and path.stat().st_mode & 0o077 == 0
    with path.open('rb') as f:
        return conn, mmap.mmap(f.fileno(), CAPACITY, access=mmap.ACCESS_READ)


def tick(conn, mem, serial, outputs, locked=False, restricted=False):
    data = bytearray(1288)
    struct.pack_into('<4sHBB', data, 0, b'VEQ3', serial, len(outputs), locked)
    for i, (w, h, name) in enumerate(outputs):
        x, y = (-1, -1) if locked or i else (w-1, h-1)
        struct.pack_into('<HHhhBB63s', data, 8+80*i, w, h, x, y,
                         (2 if restricted and i else int(serial == 2 and not i)), len(name), name)
    conn.sendall(data[:5])
    conn.sendall(data[5:])
    header = exact(conn, 140)
    magic, seq, count, pad, us = struct.unpack_from('<4sHBBI', header)
    assert (magic, seq, count, pad) == (b'VER3', serial, len(outputs), 0)
    assert 16666 <= us <= 1000000
    offset = 0
    frames = []
    for i, (width, height, _) in enumerate(outputs):
        w, h, state = struct.unpack_from('<HHI', header, 12+8*i)
        if locked or restricted:
            assert (w, h, state) == (0, 0, 2 if restricted and not i else 1)
            continue
        assert state == 0 and (w, h) == (width, height)
        pitch = ((w+63)//64)*256
        frame = b''.join(mem[offset+j*pitch:offset+j*pitch+4*w] for j in range(h))
        assert any(frame[0::4]) and set(frame[3::4]) == {255}
        frames.append(frame)
        offset += pitch*h
    assert offset <= CAPACITY
    return frames


def run(binary):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        cfg = root/'config'
        cfg.mkdir()
        env = {**os.environ, 'XDG_RUNTIME_DIR': tmp, 'XDG_CURRENT_DESKTOP': 'ubuntu:GNOME',
               'XDG_SESSION_TYPE': 'wayland', 'VOIDEYE_CONTROL_PIPE': '1'}
        env.pop('WAYLAND_DISPLAY', None)
        args = [str(binary), '--wallpaper', '--config-dir', str(cfg)]
        empty = subprocess.run(args, env=env, capture_output=True, timeout=10)
        assert empty.returncode and b'Desktop Bridge' in empty.stderr, empty.stderr
        with socket.socket(socket.AF_UNIX) as server:
            server.bind(str(root/'voideye-gnome-v3.sock'))
            server.listen(1)
            server.settimeout(15)
            for malformed in [False, True]:
                with subprocess.Popen(args, stdin=subprocess.PIPE, env=env) as process:
                    try:
                        conn, mem = attach(server, root)
                        with conn, mem:
                            if malformed:
                                conn.sendall(b'x'*1288)
                                assert process.wait(timeout=10) != 0
                                continue
                            pair = [(128, 72, b'eDP-1'), (79, 111, b'DP-2')]
                            first = tick(conn, mem, 1, pair)
                            assert not list(root.glob('*.frames'))
                            snapshot = mem[:100000]
                            time.sleep(.25)
                            assert mem[:100000] == snapshot, 'slot changed without acknowledgement'
                            # Cold software shader compilation can take longer
                            # than the animation's inactivity reset. Check a
                            # sequence including warm frames and a click edge.
                            frames = [first] + [tick(conn, mem, i, pair) for i in range(2, 6)]
                            assert all(len(set(channel)) > 1 for channel in zip(*frames)), 'static output'
                            tick(conn, mem, 6, pair, True)
                            tick(conn, mem, 7, pair[1:])
                            tick(conn, mem, 8, pair[::-1])
                            # An applied profile excludes the internal output and
                            # pauses just the selected fullscreen output.
                            (cfg/'VoidEye.json').write_text(
                                '{"config":{"monitors":["DP-2"],"gaming_mode":true}}')
                            time.sleep(.65)
                            tick(conn, mem, 9, pair, restricted=True)
                            process.stdin.close()
                            assert process.wait(timeout=8) == 0
                    finally:
                        if process.poll() is None:
                            process.kill()
                            process.wait()
    print('PASS: shared frames, two outputs, pitch, backpressure, lock, hotplug, selection, fullscreen, stop, invalid input')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    run(parser.parse_args().binary.resolve())
