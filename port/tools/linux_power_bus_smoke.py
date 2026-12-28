#!/usr/bin/env python3
"""Exercise the real power worker on an isolated bus. Never simulates lock/power on the user's actual bus.
Usage: python3 port/tools/linux_power_bus_smoke.py path/to/voideye-port-rust-test-executable
or:    python3 port/tools/linux_power_bus_smoke.py --cargo (builds the tests)
Needs dbus-run-session, system Python with PyGObject, runtime libsystemd.
"""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading

if len(sys.argv) != 2:
    raise SystemExit(__doc__)
if os.environ.get("VOIDEYE_PRIVATE_POWER_CHILD") != "1":
    command = ["/usr/bin/dbus-run-session", "--", sys.executable, __file__, sys.argv[1]]
    raise SystemExit(subprocess.run(command, env={**os.environ,"VOIDEYE_PRIVATE_POWER_CHILD":"1"}).returncode)

from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
loop = GLib.MainLoop()
exit_code = 1
with tempfile.TemporaryDirectory(prefix="voideye-private-power-") as directory:
    state = Path(directory) / "hints"
    state.write_text("0 0")
    registrations=[]
    for name,objpath,interface,prop,index in (
        ("org.freedesktop.login1", "/org/freedesktop/login1/session/auto","org.freedesktop.login1.Session","LockedHint",0),
        ("org.freedesktop.UPower", "/org/freedesktop/UPower","org.freedesktop.UPower","OnBattery",1),
    ):
        spec = Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="{interface}"><property name="{prop}" type="b" access="read"/></interface></node>')
        def read(connection, sender, path, iface, key, *, ix=index):
            bits = state.read_text().split()
            return GLib.Variant("b", bits[ix] == "1")
        registrations.append((spec,read,bus.register_object(objpath,spec.interfaces[0],None,read,None)))
        reply=bus.call_sync("org.freedesktop.DBus","/org/freedesktop/DBus","org.freedesktop.DBus",
                            "RequestName",GLib.Variant("(su)",(name,4)),
                            GLib.VariantType.new("(u)"),Gio.DBusCallFlags.NONE,3000,None)
        assert reply.unpack() == (1,), (name,reply)
    def run():
        global exit_code
        args=["private_system_bus_worker","--ignored","--nocapture"]
        cmd=([os.environ.get("CARGO","cargo"),"test","--locked","--manifest-path",
               str(Path(__file__).resolve().parents[1]/"app"/"Cargo.toml"),"--",*args]
             if sys.argv[1]=="--cargo" else [str(Path(sys.argv[1]).resolve()),*args])
        env={**os.environ,"DBUS_SYSTEM_BUS_ADDRESS":os.environ["DBUS_SESSION_BUS_ADDRESS"],
             "VOIDEYE_PRIVATE_POWER_STATE":str(state)}
        try:
            p=subprocess.run(cmd,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,timeout=900)
            print(p.stdout,flush=True)
            # Rust test harness otherwise succeeds even if no test matched.
            exit_code=0 if p.returncode==0 and "1 passed;" in p.stdout and "private_system_bus_worker ... ok" in p.stdout else 1
        finally:
            GLib.idle_add(loop.quit)
    threading.Thread(target=run,daemon=True).start()
    loop.run()
raise SystemExit(exit_code)
