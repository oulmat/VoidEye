"""Private, optional SNI/DBusMenu adapter. Commands go only to owning console pipes."""
import os
import sys
import gi
gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

V = GLib.Variant
ITEM = "org.kde.StatusNotifierItem"
WATCH = "org.kde.StatusNotifierWatcher"
MENU = "com.canonical.dbusmenu"
IPATH = "/StatusNotifierItem"
MPATH = "/MenuBar"
WPATH = "/StatusNotifierWatcher"

def arg(t, direction):
    return '<arg type="%s" direction="%s"/>' % (t, direction)

def desc(name, inputs=(), props=None, signals=None):
    methods = []
    for call, ins, outs in inputs:
        methods.append('<method name="%s">%s%s</method>' % (call, ''.join(arg(t, "in") for t in ins), ''.join(arg(t, "out") for t in outs)))
    props = props or {}
    fields = ['<property name="%s" type="%s" access="read"/>' % (key, v.get_type_string()) for key,v in props.items()]
    sig = ['<signal name="%s">%s</signal>' % (n, ''.join('<arg type="%s"/>' % t for t in ts)) for n,ts in signals or ()]
    xml = '<node><interface name="%s">%s</interface></node>' % (name, ''.join(methods + fields + sig))
    return Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0]

def properties(p):
    def get(connection, sender, path, interface, key):
        return p[key]
    return get

def eye(size):
    px = bytearray()
    for y in range(size):
        for x in range(size):
            fx, fy = (2*x+1-size)/size, (2*y+1-size)/size
            inside = abs(fx) < .96 and abs(fy) < .55*(1-fx*fx/.96**2)
            pupil = fx*fx + fy*fy < .095
            px.extend((255, 40, 100, 89) if inside and pupil else (255,125,228,190) if inside else (0,0,0,0))
    return size,size,bytes(px)

class Tray:
    def __init__(self):
        self.loop = GLib.MainLoop()
        self.bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.owner = None
        self.last = None
        self.running, self.ru, self.rev = False, False, 1
        self.buf = bytearray()
        self.sprops = {
            "Category":V("s","ApplicationStatus"),"Id":V("s","VoidEye"),"Title":V("s","VoidEye"),
            "Status":V("s","Active"),"WindowId":V("u",0),"IconName":V("s",""),
            "IconPixmap":V("a(iiay)",[eye(22),eye(32)]),
            "OverlayIconName":V("s",""),"OverlayIconPixmap":V("a(iiay)",[]),
            "AttentionIconName":V("s",""),"AttentionIconPixmap":V("a(iiay)",[]),
            "AttentionMovieName":V("s",""),"ToolTip":V("(sa(iiay)ss)",("",[],"VoidEye","Signal Studio")),
            "ItemIsMenu":V("b",False),"Menu":V("o",MPATH)
        }
        self.mprops = {"Version":V("u",3),"TextDirection":V("s","ltr"),"Status":V("s","normal"),"IconThemePath":V("as",[])}
        si=desc(ITEM,[("Activate",["i","i"],[]),("SecondaryActivate",["i","i"],[]),("ContextMenu",["i","i"],[]),("Scroll",["i","s"],[])],props=self.sprops)
        mi=desc(MENU,[
            ("GetLayout",["i","i","as"],["u","(ia{sv}av)"]),("GetGroupProperties",["ai","as"],["a(ia{sv})"]),
            ("GetProperty",["i","s"],["v"]),("Event",["i","s","v","u"],[]),("EventGroup",["a(isvu)"],["ai"]),
            ("AboutToShow",["i"],["b"]),("AboutToShowGroup",["ai"],["ai","ai"])
        ],props=self.mprops,signals=[("LayoutUpdated",["u","i"])])
        self.reg = [self.bus.register_object(IPATH,si,self.item,properties(self.sprops),None),
                    self.bus.register_object(MPATH,mi,self.menu,properties(self.mprops),None)]
        if not all(self.reg): raise RuntimeError("Could not export tray")
        self.watch = Gio.bus_watch_name_on_connection(self.bus,WATCH,Gio.BusNameWatcherFlags.NONE,self.appeared,self.vanished)
        self.sub = self.bus.signal_subscribe(None,WATCH,None,WPATH,None,Gio.DBusSignalFlags.NONE,self.watch_signal)
        self.bus.connect("closed",lambda *_: self.loop.quit())
        os.set_blocking(0,False)
        GLib.io_add_watch(0,GLib.IOCondition.IN|GLib.IOCondition.HUP|GLib.IOCondition.ERR,self.input)
    def emit(self,s):
        try: print(s,flush=True)
        except (BrokenPipeError,OSError): self.loop.quit()
    def ready(self,yes):
        if self.last!=yes:
            self.last=yes
            self.emit("READY" if yes else "NO_HOST")
    def appeared(self,bus,name,owner):
        self.owner=owner
        def registered(b,res,*_):
            if self.owner!=owner: return
            try: b.call_finish(res)
            except GLib.Error: self.ready(False); return
            self.refresh_host(owner)
        bus.call(owner,WPATH,WATCH,"RegisterStatusNotifierItem",V("(s)",(IPATH,)),None,Gio.DBusCallFlags.NONE,2500,None,registered)
    def refresh_host(self,owner):
        def done(b,res,*_):
            if self.owner!=owner: return
            try: yes=bool(b.call_finish(res).unpack()[0])
            except GLib.Error: yes=False
            self.ready(yes)
        self.bus.call(owner,WPATH,"org.freedesktop.DBus.Properties","Get",V("(ss)",(WATCH,"IsStatusNotifierHostRegistered")),GLib.VariantType.new("(v)"),Gio.DBusCallFlags.NONE,2500,None,done)
    def vanished(self,bus,name):
        self.owner=None
        self.ready(False)
    def watch_signal(self,bus,sender,path,iface,signal,params,*_):
        if sender==self.owner and signal in ("StatusNotifierHostRegistered","StatusNotifierHostUnregistered"):
            self.refresh_host(sender)
    def input(self,fd,cond):
        if cond & (GLib.IOCondition.HUP|GLib.IOCondition.ERR): self.loop.quit(); return False
        try: chunk=os.read(0,256)
        except BlockingIOError: return True
        if not chunk: self.loop.quit(); return False
        self.buf.extend(chunk)
        if len(self.buf)>1024: self.loop.quit(); return False
        while b"\n" in self.buf:
            line,_,self.buf=self.buf.partition(b"\n")
            if line in (b"EN 0",b"RU 0",b"EN 1",b"RU 1"):
                self.ru,self.running=line.startswith(b"RU"),line.endswith(b"1")
                self.rev=(self.rev+1) & 0xffffffff
                self.bus.emit_signal(None,MPATH,MENU,"LayoutUpdated",V("(ui)",(self.rev,0)))
        return True
    def fields(self,i,names):
        labels=("","Открыть настройки","Запустить обои","Остановить обои","Выход") if self.ru else ("","Show settings","Start wallpaper","Stop wallpaper","Quit")
        p = {"children-display":V("s","submenu")} if i==0 else {"label":V("s",labels[i]),"enabled":V("b",i not in (2,3) or ((i==3)==self.running)),"visible":V("b",True)}
        return {k:v for k,v in p.items() if not names or k in names}
    def event(self,i,name):
        if not 0<=i<=4: return False
        if name=="clicked" and i and (i not in (2,3) or ((i==3)==self.running)):
            self.emit(("","SHOW","START","STOP","QUIT")[i])
        return True
    def item(self,b,s,path,iface,m,params,inv):
        if m in ("Activate","SecondaryActivate"): self.emit("SHOW")
        inv.return_value(None)
    def menu(self,b,s,path,iface,m,params,inv):
        p=params.unpack(); out=None
        try:
            if m=="GetLayout":
                i,depth,names=p
                if i not in range(5): raise ValueError()
                children=[V("(ia{sv}av)",(j,self.fields(j,names),[])) for j in range(1,5)] if i==0 and depth!=0 else []
                out=V("(u(ia{sv}av))",(self.rev,(i,self.fields(i,names),children)))
            elif m=="GetGroupProperties":
                ids,names=p
                out=V("(a(ia{sv}))",([(i,self.fields(i,names)) for i in ids or range(5) if i in range(5)],))
            elif m=="GetProperty":
                i,key=p
                if i not in range(5): raise ValueError()
                out=V("(v)",(self.fields(i,[])[key],))
            elif m=="Event":
                if not self.event(p[0],p[1]): raise ValueError()
            elif m=="EventGroup": out=V("(ai)",([i for i,n,_,_ in p[0] if not self.event(i,n)],))
            elif m=="AboutToShow": out=V("(b)",(False,))
            elif m=="AboutToShowGroup": out=V("(aiai)",([],[i for i in p[0] if i not in range(5)]))
            inv.return_value(out)
        except (ValueError, KeyError, IndexError):
            inv.return_dbus_error("com.canonical.dbusmenu.Error.InvalidMenuItem","No such menu item/property")
if __name__=="__main__":
    Tray().loop.run()
