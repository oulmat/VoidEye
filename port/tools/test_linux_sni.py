#!/usr/bin/env python3
"""Real SNI/DBusMenu round trip, without using the user's tray or session.
Run: dbus-run-session -- /usr/bin/python3 port/tools/test_linux_sni.py
"""
from pathlib import Path
import os, selectors, subprocess, sys, time
from gi.repository import Gio, GLib

V=GLib.Variant
WATCH="org.kde.StatusNotifierWatcher"
WP="/StatusNotifierWatcher"
def watcher():
    conn=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    xml='<node><interface name="'+WATCH+'"><method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method><property name="IsStatusNotifierHostRegistered" type="b" access="read"/></interface></node>'
    node=Gio.DBusNodeInfo.new_for_xml(xml)
    def register(_,sender,path,iface,m,args,inv):
        print(sender,args.unpack()[0],flush=True); inv.return_value(None)
    conn.register_object(WP,node.interfaces[0],register,lambda *_: V("b",True),None)
    owner=Gio.bus_own_name_on_connection(conn,WATCH,Gio.BusNameOwnerFlags.DO_NOT_QUEUE,None,None)
    GLib.MainLoop().run()
def line(proc):
    with selectors.DefaultSelector() as sel:
        sel.register(proc.stdout,selectors.EVENT_READ)
        if not sel.select(5): raise TimeoutError("Missing signal from "+str(proc.pid))
        s=proc.stdout.readline().strip()
        if not s: raise RuntimeError("Helper exited: "+repr(proc.poll()))
        return s
def check():
    if not os.environ.get("DBUS_SESSION_BUS_ADDRESS") or os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY"):
        raise SystemExit("Use a private dbus-run-session without DISPLAY / WAYLAND_DISPLAY.")
    helper=Path(__file__).resolve().parents[1]/"app/src/settings/linux_desktop/tray.py"
    bus=Gio.bus_get_sync(Gio.BusType.SESSION,None)
    has=bus.call_sync("org.freedesktop.DBus","/org/freedesktop/DBus","org.freedesktop.DBus","NameHasOwner",V("(s)",(WATCH,)),None,0,500,None)
    if has.unpack()[0]: raise SystemExit("A real watcher already exists; refusing to run.")
    h=subprocess.Popen([sys.executable,"-I","-u",str(helper)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
    w=None
    try:
        assert line(h)=="NO_HOST"
        w=subprocess.Popen([sys.executable,"-I","-u",__file__,"--watch"],stdout=subprocess.PIPE,text=True)
        dest,path=line(w).split()
        assert path=="/StatusNotifierItem" and line(h)=="READY"
        def call(p,i,m,args=None):
            return bus.call_sync(dest,p,i,m,args,None,Gio.DBusCallFlags.NONE,1200,None).unpack()
        def menu(m,args): return call("/MenuBar","com.canonical.dbusmenu",m,args)
        assert call(path,"org.freedesktop.DBus.Properties","Get",V("(ss)",("org.kde.StatusNotifierItem","IconPixmap")))[0][0][:2]==(22,22)
        def layout(): return menu("GetLayout",V("(iias)",(0,-1,[])))[1][2]
        children=layout()
        assert [x[1]["label"] for x in children]==["Show settings","Start wallpaper","Stop wallpaper","Quit"]
        assert children[1][1]["enabled"] and not children[2][1]["enabled"]
        call(path,"org.kde.StatusNotifierItem","Activate",V("(ii)",(0,0)))
        assert line(h)=="SHOW"
        def event(i): menu("Event",V("(isvu)",(i,"clicked",V("s",""),0)))
        event(3); event(2); assert line(h)=="START"    # disabled Stop never dispatched
        h.stdin.write("RU 1\n");h.stdin.flush()
        for _ in range(50):
            children=layout()
            if children[0][1]["label"]=="Открыть настройки": break
            time.sleep(.02)
        assert children[0][1]["label"]=="Открыть настройки" and children[2][1]["enabled"]
        event(3); assert line(h)=="STOP"
        event(4); assert line(h)=="QUIT"
        w.terminate();w.wait(3);assert line(h)=="NO_HOST";w=None
        h.stdin.close();assert h.wait(3)==0
        print("PASS: missing/appearing/disappearing tray host, icon, DBusMenu layout, RU/EN, disabled item, start/stop/show/quit, lease EOF")
    finally:
        for p in (w,h):
            if p is not None and p.poll() is None: p.terminate();p.wait(3)
if __name__=="__main__":
    if "--watch" in sys.argv: watcher()
    else: check()
