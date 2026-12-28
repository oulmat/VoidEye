import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import St from 'gi://St';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {request, response} from './wire.js';
import {isWaylandSession} from './compat.js';

const PRI = GLib.PRIORITY_DEFAULT;
const noFollow = Gio.FileQueryInfoFlags.NOFOLLOW_SYMLINKS;
const closed = GLib.IOCondition.HUP | GLib.IOCondition.ERR | GLib.IOCondition.NVAL;
const endpointName = 'voideye-gnome-v1.sock';

function readChunk(input, n, cancel) {
    return new Promise((resolve, reject) => input.read_bytes_async(n, PRI, cancel,
        (s, r) => {try {resolve(s.read_bytes_finish(r));} catch (e) {reject(e);}}));
}
async function readExact(input, count, cancel) {
    const first = await readChunk(input, count, cancel);
    if (first.get_size() === count) return first;
    if (!first.get_size()) throw new Error('Renderer disconnected');
    const data = new Uint8Array(count);
    let at = first.get_size(); data.set(first.get_data());
    while (at < count) {
        const part = await readChunk(input, count - at, cancel);
        if (!part.get_size()) throw new Error('Incomplete renderer frame');
        data.set(part.get_data(), at); at += part.get_size();
    }
    return GLib.Bytes.new(data);
}
function send(output, b, cancel) {
    return new Promise((resolve,reject) => output.write_all_async(b, PRI, cancel, (s,r) => {
        try {
            const [ok, n] = s.write_all_finish(r);
            if (!ok || n !== b.length) throw new Error('Incomplete frame request');
            resolve();
        } catch(e) {reject(e);}
    }));
}
function hidden() {
    return Boolean(Main.sessionMode.isLocked || Main.sessionMode.isGreeter || Main.overview.visible || Main.modalCount > 0);
}
// Never attach an input listener. Sample only exposed desktop pixels on our own
// monitor; Shell chrome, app windows, overview and lock-screen input are not forwarded.
function desktopPointer(m, group) {
    const [x,y,mods] = global.get_pointer();
    if (x<m.x || y<m.y || x>=m.x+m.width || y>=m.y+m.height) return [null,false];
    let actor = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
    let allowed = actor === global.stage;
    for (; actor; actor = actor.get_parent()) {
        if (actor === group) { allowed=true; break; }
        if (actor instanceof Meta.WindowActor) {
            allowed = actor.meta_window.get_window_type() === Meta.WindowType.DESKTOP; break;
        }
    }
    return allowed ? [[Math.floor(x-m.x), Math.floor(y-m.y)], Boolean(mods & Clutter.ModifierType.BUTTON1_MASK)] : [null,false];
}
function close(connection) {
    try { connection.close(null); } catch (_) { /* peer already closed */ }
}
export default class VoidEyeExtension extends Extension {
    enable() {
        this._enabled=true;
        this._signals=[];
        try {
            if (!isWaylandSession(Meta, GLib.getenv('XDG_SESSION_TYPE')) || !Main.layoutManager._backgroundGroup)
                throw new Error('VoidEye requires GNOME Shell Wayland with its normal background group');
            const dir=GLib.getenv('XDG_RUNTIME_DIR');
            if (!dir || !GLib.path_is_absolute(dir)) throw new Error('Missing private XDG runtime directory');
            const info=Gio.File.new_for_path(dir).query_info('unix::uid,unix::mode',noFollow,null);
            const mode=info.get_attribute_uint32('unix::mode');
            if ((mode & 0o170000) !== 0o040000 || (mode & 0o077)!==0 ||
                info.get_attribute_uint32('unix::uid') !== Gio.Credentials.new().get_unix_user())
                throw new Error('Refusing non-private XDG runtime directory');
            const path=GLib.build_filenamev([dir,endpointName]);
            const service=this._service=new Gio.SocketService();
            const file=Gio.File.new_for_path(path);
            // Do not unlink on EADDRINUSE: another session may own that socket.
            service.add_address(Gio.UnixSocketAddress.new(path), Gio.SocketType.STREAM, Gio.SocketProtocol.DEFAULT, null);
            this._file=file;
            this._inode=file.query_info('unix::inode',noFollow,null).get_attribute_uint64('unix::inode');
            this._incoming=service.connect('incoming', (_service,conn) => {
                try {
                    const peer=conn.get_socket().get_credentials();
                    if (this._client?.conn.get_socket().condition_check(closed)) this._disconnect(this._client);
                    if (!this._enabled || this._client || !peer.is_same_user(Gio.Credentials.new())) {close(conn);return true;}
                    this._client={conn,cancel:new Gio.Cancellable(),timer:0,watchdog:0,busy:false,first:true};
                    this._schedule(this._client,1);
                } catch(e) {close(conn);console.warn('VoidEye: '+e.message);}
                return true;
            });
            for (const [object,signal] of [[Main.sessionMode,'updated'],[Main.layoutManager,'monitors-changed'],
                [Main.overview,'showing'],[Main.overview,'hidden']]) {
                const id=object.connect(signal,()=>{ this._actor?.hide(); }); this._signals.push([object,id]);
            }
            service.start();
        } catch(e) {this.disable();throw e;}
    }
    _schedule(c, ms) {
        if (this._client !== c || c.timer) return;
        c.timer=GLib.timeout_add(PRI,ms,()=>{
            c.timer=0;
            this._tick(c).catch(e=>{
                if(this._client === c) {
                    if (!c.cancel.is_cancelled() && !/disconnected|Broken pipe|closed/i.test(e.message)) console.warn('VoidEye: '+e.message);
                    this._disconnect(c);
                }
            });
            return GLib.SOURCE_REMOVE;
        });
    }
    async _tick(c) {
        if(this._client!==c || c.busy) return;
        if(c.conn.get_socket().condition_check(closed)) {this._disconnect(c);return;}
        const m=Main.layoutManager.primaryMonitor, group=Main.layoutManager._backgroundGroup;
        const base=m && Main.layoutManager._bgManagers?.[m.index]?.backgroundActor;
        if(!base || !group || base.get_parent()!==group || hidden()) {this._actor?.hide();this._schedule(c,500);return;}
        c.busy=true;
        c.watchdog=GLib.timeout_add(PRI,c.first ? 75000 : 20000,()=>{c.watchdog=0;this._disconnect(c);return GLib.SOURCE_REMOVE;});
        const fullscreen=Boolean(m.inFullscreen);
        const [point,button]=fullscreen ? [null,false] : desktopPointer(m,group);
        await send(c.conn.get_output_stream(),request(m.width,m.height,point,button,fullscreen),c.cancel);
        const input=c.conn.get_input_stream();
        const header=response((await readExact(input,16,c.cancel)).get_data());
        let data;
        if(!header.paused) data=await readExact(input,header.bytes,c.cancel);
        if(this._client!==c) return;
        GLib.Source.remove(c.watchdog); c.watchdog=0; c.busy=false;
        if(hidden() || !data || m!==Main.layoutManager.primaryMonitor || group!==Main.layoutManager._backgroundGroup || base!==Main.layoutManager._bgManagers?.[m.index]?.backgroundActor || base.get_parent()!==group) {
            this._actor?.hide();
        } else {
            if(!this._actor || this._actor.get_parent()!==group) {
                this._actor?.destroy();
                this._image=St.ImageContent.new_with_preferred_size(header.w,header.h);
                this._actor=new Clutter.Actor({name:'voideye-background',reactive:false,content:this._image,
                    content_gravity:Clutter.ContentGravity.RESIZE_FILL});
                group.add_child(this._actor);
            }
            const args=[data,Cogl.PixelFormat.RGBA_8888,header.w,header.h,4*header.w];
            // Mutter 48 moved image upload into St, where an explicit Cogl context is needed.
            if (Clutter.Image && this._image instanceof Clutter.Image) this._image.set_bytes(...args);
            else this._image.set_bytes(global.stage.context.get_backend().get_cogl_context(), ...args);
            this._actor.set_position(m.x,m.y);this._actor.set_size(m.width,m.height);
            // Only reorder inside the background group, never in the window stack.
            if(base.get_next_sibling()!==this._actor) group.set_child_above_sibling(this._actor,base);
            this._actor.show();c.first=false;
        }
        this._schedule(c,header.delay);
    }
    _disconnect(c) {
        if(this._client!==c) return;
        this._client=null;
        if(c.timer) GLib.Source.remove(c.timer);
        if(c.watchdog) GLib.Source.remove(c.watchdog);
        c.cancel.cancel();close(c.conn);
        this._actor?.destroy();this._actor=null;this._image=null;
    }
    disable() {
        this._enabled=false;
        if(this._client) this._disconnect(this._client);
        for(const [object,id] of (this._signals??[])) object.disconnect(id);
        this._signals=[];
        if(this._service) {
            if(this._incoming) this._service.disconnect(this._incoming);
            this._incoming=0;this._service.stop();this._service.close();this._service=null;
        }
        if(this._file) {
            try {
                const i=this._file.query_info('unix::mode,unix::inode',noFollow,null);
                if((i.get_attribute_uint32('unix::mode')&0o170000)===0o140000 &&
                    i.get_attribute_uint64('unix::inode')===this._inode) this._file.delete(null);
            } catch(_) { /* absent or replaced: never remove somebody else's file */ }
            this._file=null;this._inode=null;
        }
    }
}
