import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import St from 'gi://St';
import * as Background from 'resource:///org/gnome/shell/ui/background.js';
import {Extension, InjectionManager} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {CAPACITY, RESPONSE, geometry, local, gaze, request, response} from './wire.js';
import {isWaylandSession, uploader, recoverStaleSocket} from './compat.js';

const PRI = GLib.PRIORITY_DEFAULT;
const noFollow = Gio.FileQueryInfoFlags.NOFOLLOW_SYMLINKS;
const closed = GLib.IOCondition.HUP | GLib.IOCondition.ERR | GLib.IOCondition.NVAL;
const endpointName = 'voideye-gnome-v4.sock';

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

function locked() {
    return Boolean(Main.sessionMode.isLocked || Main.sessionMode.isGreeter);
}

function exposed(group, x, y) {
    if (locked() || Main.overview.visible || Main.modalCount > 0)
        return false;
    const hit = global.stage.get_actor_at_pos(Clutter.PickMode.REACTIVE, x, y);
    // Desktop windows can belong to file managers. Never treat them as empty space.
    for (let actor = hit; actor && actor !== group; actor = actor.get_parent()) {
        if (actor instanceof Meta.BackgroundActor && actor.get_parent() === group)
            return true;
    }
    return false;
}

function close(connection) {
    connection.close_async(PRI, null, (s, r) => {
        try { s.close_finish(r); } catch (_) { /* peer closed */ }
    });
}

async function mapping(c, dir) {
    const bytes = (await readExact(c.conn.get_input_stream(), 20, c.cancel)).get_data();
    if (bytes[0] !== 86 || bytes[1] !== 69 || bytes[2] !== 77 || bytes[3] !== 51)
        throw new Error('Invalid shared frame handshake');
    const token = Array.from(bytes.subarray(4), x => x.toString(16).padStart(2, '0')).join('');
    const path = GLib.build_filenamev([dir, 'voideye-' + token + '.frames']);
    const file = Gio.File.new_for_path(path);
    const info = await new Promise((resolve, reject) =>
        file.query_info_async('unix::uid,unix::mode,standard::size', noFollow, PRI, c.cancel,
            (s, r) => {
                try { resolve(s.query_info_finish(r)); } catch (e) { reject(e); }
            }));
    if (c.cancel.is_cancelled() || info.get_size() !== CAPACITY ||
        (info.get_attribute_uint32('unix::mode') & 0o170077) !== 0o100000 ||
        info.get_attribute_uint32('unix::uid') !== Gio.Credentials.new().get_unix_user())
        throw new Error('Unsafe shared frame file');
    const map = GLib.MappedFile.new(path, false);
    if (map.get_length() !== CAPACITY)
        throw new Error('Unexpected shared frame size');
    return map.get_bytes();
}

function slice(bytes, {offset, length}) {
    return bytes.new_from_bytes
        ? bytes.new_from_bytes(offset, length)
        : GLib.Bytes.new_from_bytes(bytes, offset, length);
}

function background(image) {
    return new Clutter.Actor({
        name: 'voideye-background', reactive: false, content: image,
        content_gravity: Clutter.ContentGravity.RESIZE_FILL,
    });
}

export default class VoidEyeExtension extends Extension {
    enable() {
        this._enabled=true;
        this._signals = [];
        this._screens = new Map();
        this._mirrors = new Set();
        this._layout = 0;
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
            const address = Gio.UnixSocketAddress.new(path);
            const bind = () => service.add_address(address, Gio.SocketType.STREAM, Gio.SocketProtocol.DEFAULT, null);
            try {
                bind();
            } catch (e) {
                // Only recover this private socket after a positive connection-refused probe.
                if (!e.matches?.(Gio.io_error_quark(), Gio.IOErrorEnum.ADDRESS_IN_USE)) throw e;
                if (!recoverStaleSocket(Gio, file, Gio.File.new_for_path(dir), address,
                    Gio.Credentials.new().get_unix_user())) throw e;
                bind();
            }
            this._file=file;
            this._inode=file.query_info('unix::inode',noFollow,null).get_attribute_uint64('unix::inode');
            this._incoming=service.connect('incoming', (_service,conn) => {
                try {
                    const peer=conn.get_socket().get_credentials();
                    if (this._client?.conn.get_socket().condition_check(closed)) this._disconnect(this._client);
                    if (!this._enabled || this._client || !peer.is_same_user(Gio.Credentials.new())) {close(conn);return true;}
                    const c = this._client = {
                        conn, cancel: new Gio.Cancellable(), timer: 0, watchdog: 0,
                        first: true, serial: 0, next: 0, press: null, dir,
                        batches: 0, latency: 0, since: 0,
                    };
                    this._schedule(c, 1);
                } catch (e) {
                    close(conn);
                    console.warn('VoidEye: ' + e.message);
                }
                return true;
            });
            this._upload = uploader(St, Clutter, Cogl, global.stage);
            this._listen(Main.layoutManager, 'monitors-changed', () => this._refresh());
            this._listen(Main.sessionMode, 'updated', () => {
                if (this._client)
                    this._client.press = null;
            });
            // Capture before GNOME's background gestures consume the press.
            this._listen(global.stage, 'captured-event', (_actor, event) => this._capturePress(event));
            this._refresh();
            this._workspaceBackgrounds();
            service.start();
        } catch (e) {
            this.disable();
            throw e;
        }
    }

    _listen(object, signal, callback) {
        this._signals.push([object, object.connect(signal, callback)]);
    }

    _refresh() {
        const generation = ++this._layout;
        if (this._client)
            this._client.press = null;
        this._names = new Map();
        const manager = global.backend.get_monitor_manager();
        const add = name => {
            if (!/^[!-~]{1,63}$/.test(name))
                return;
            const index = manager.get_monitor_for_connector(name);
            if (index >= 0 && !this._names.has(index))
                this._names.set(index, name);
        };
        if (manager.get_monitors) {
            for (const monitor of manager.get_monitors())
                add(monitor.get_connector());
            return;
        }
        // Older Mutter exports connector -> index but no monitor enumeration.
        // Query asynchronously only at topology changes, never during a frame.
        this._query?.cancel();
        this._query = new Gio.Cancellable();
        Gio.DBus.session.call('org.gnome.Mutter.DisplayConfig', '/org/gnome/Mutter/DisplayConfig',
            'org.gnome.Mutter.DisplayConfig', 'GetCurrentState', null, null,
            Gio.DBusCallFlags.NONE, 3000, this._query, (bus, result) => {
                try {
                    const state = bus.call_finish(result);
                    if (this._enabled && this._layout === generation) {
                        for (const [spec] of state.deepUnpack()[1])
                            add(spec[0]);
                        this._layout++;
                    }
                } catch (e) {
                    if (this._enabled && generation === this._layout)
                        console.warn('VoidEye monitor names: ' + e.message);
                }
            });
    }

    // Shell constructs separate background groups for workspace transitions
    // and Overview. Share the existing content. Never replace Meta.Background,
    // modify its clipping properties or move application/desktop windows.
    _workspaceBackgrounds() {
        const proto = Background.BackgroundManager.prototype;
        if (typeof proto._createBackgroundActor !== 'function')
            return;
        this._injections = new InjectionManager();
        const extension = this;
        this._injections.overrideMethod(proto, '_createBackgroundActor', original =>
            function (...args) {
                const base = original.apply(this, args);
                if (this._controlPosition === false && this._container instanceof Meta.BackgroundGroup) {
                    const mirror = {base, index: this._monitorIndex, actor: null};
                    extension._mirrors.add(mirror);
                    mirror.signal = base.connect('destroy', () => {
                        extension._mirrors.delete(mirror);
                        mirror.actor?.destroy();
                    });
                    extension._syncMirror(mirror);
                }
                return base;
            });
    }

    _syncMirror(mirror) {
        const image = this._screens.get(mirror.index)?.image;
        if (!image) {
            mirror.actor?.destroy();
            mirror.actor = null;
        } else if (!mirror.actor) {
            const actor = mirror.actor = background(image);
            const group = mirror.base.get_parent();
            // The Overview bin allocates both siblings to its full work area.
            // A size-only constraint on a child leaves it centred at the
            // original zero-size allocation on Mutter 51.
            if (group.layout_manager instanceof Clutter.BinLayout) {
                actor.set({
                    x_expand: true, y_expand: true,
                    x_align: Clutter.ActorAlign.FILL, y_align: Clutter.ActorAlign.FILL,
                });
            } else {
                actor.add_constraint(new Clutter.BindConstraint({
                    source: mirror.base, coordinate: Clutter.BindCoordinate.ALL,
                }));
            }
            actor.connect('destroy', () => {
                if (mirror.actor === actor)
                    mirror.actor = null;
            });
            group.insert_child_above(actor, mirror.base);
        } else {
            mirror.actor.content = image;
        }
    }

    _schedule(c, ms) {
        if (this._client !== c || c.timer)
            return;
        c.timer = GLib.timeout_add(PRI, ms, () => {
            c.timer = 0;
            this._tick(c).catch(e => {
                if (this._client === c) {
                    if (!c.cancel.is_cancelled() && !/disconnected|Broken pipe|closed|Connection reset by peer/i.test(e.message))
                        console.warn('VoidEye: ' + e.message);
                    this._disconnect(c);
                }
            });
            return GLib.SOURCE_REMOVE;
        });
    }

    _capturePress(event) {
        if (this._client && event.type() === Clutter.EventType.BUTTON_PRESS && event.get_button() === 1) {
            const group = Main.layoutManager._backgroundGroup;
            const [x, y] = event.get_coords();
            if (exposed(group, x, y))
                this._client.press = [x, y];
        }
        return Clutter.EVENT_PROPAGATE;
    }

    _samples(c, monitors, paused) {
        const group = Main.layoutManager._backgroundGroup;
        const [x, y] = global.get_pointer();
        const press = c.press;
        c.press = null;
        const desktopInput = !paused && !locked() && !Main.overview.visible && !(Main.modalCount > 0);
        const tapPoint = desktopInput && press && exposed(group, ...press) ? press : null;
        return monitors.map(m => {
            const fullscreen = Boolean(m.inFullscreen);
            const interactive = desktopInput && !fullscreen;
            const tap = interactive && tapPoint && local(m, ...tapPoint);
            const point = interactive ? tap || gaze(m, x, y) : null;
            return {...geometry(m), id: this._names.get(m.index) ?? '',
                point, click: Boolean(tap), fullscreen};
        });
    }

    async _tick(c) {
        if (c.conn.get_socket().condition_check(closed)) {
            this._disconnect(c);
            return;
        }
        c.watchdog = GLib.timeout_add(PRI, c.first ? 75000 : 20000, () => {
            c.watchdog = 0;
            this._disconnect(c);
            return GLib.SOURCE_REMOVE;
        });
        if (!c.bytes)
            c.bytes = await mapping(c, c.dir);
        if (this._client !== c)
            return;
        const start = GLib.get_monotonic_time();
        const generation = this._layout;
        const monitors = Main.layoutManager.monitors.slice();
        const paused = locked();
        const outputs = this._samples(c, monitors, paused);
        c.serial = (c.serial + 1) & 0xffff;
        await send(c.conn.get_output_stream(), request(c.serial, outputs, paused), c.cancel);
        const data = await readExact(c.conn.get_input_stream(), RESPONSE, c.cancel);
        if (this._client !== c)
            return;
        const {period, frames} = response(data.get_data(), c.serial, outputs);
        GLib.Source.remove(c.watchdog);
        c.watchdog = 0;
        // A monitor change invalidates all pending coordinates. Keep the last
        // complete content until the new batch is ready, including during modals.
        const uploadStart = GLib.get_monotonic_time();
        if (generation === this._layout && !paused && !locked()) {
            const keep = new Set();
            monitors.forEach((m, i) => {
                const f = frames[i];
                if (f.state !== 2)
                    keep.add(m.index);
                if (f.state === 0) {
                    this._paint(m, f, slice(c.bytes, f));
                    c.first = false;
                }
            });
            for (const [index, screen] of this._screens) {
                if (!keep.has(index)) {
                    screen.actor.destroy();
                    this._screens.delete(index);
                    for (const mirror of this._mirrors) {
                        if (mirror.index === index)
                            this._syncMirror(mirror);
                    }
                }
            }
        }
        // Absolute deadlines avoid adding render + transfer time to every
        // interval. Discard missed ticks, never run a catch-up queue.
        const now = GLib.get_monotonic_time();
        if (generation === this._layout && !paused && !locked() && frames.some(f => f.state === 0)) {
            if (c.since) {
                c.batches++;
                c.latency += now - start;
            } else {
                c.since = now;
            }
            c.last = now;
            // Keep synchronous texture uploads from consuming the entire Shell
            // main loop on high-DPI or bandwidth-limited machines.
            c.uploadUs = 0.9 * (c.uploadUs ?? 0) + 0.1 * Math.min(now - uploadStart, 100000);
        }
        const interval = Math.max(period, 4 * (c.uploadUs ?? 0));
        c.next = Math.max(start - interval, c.next || start) + interval;
        if (c.next < now)
            c.next = now;
        this._schedule(c, Math.max(1, Math.round((c.next - now) / 1000)));
    }

    _paint(m, frame, bytes) {
        let screen = this._screens.get(m.index);
        const group = Main.layoutManager._backgroundGroup;
        if (!screen) {
            const image = St.ImageContent.new_with_preferred_size(frame.w, frame.h);
            this._upload(image, bytes, frame);
            const actor = background(image);
            screen = {image, actor};
            this._screens.set(m.index, screen);
            group.add_child(actor);
            for (const mirror of this._mirrors) {
                if (mirror.index === m.index)
                    this._syncMirror(mirror);
            }
        } else {
            this._upload(screen.image, bytes, frame);
        }
        const {actor} = screen;
        actor.set_position(m.x, m.y);
        actor.set_size(m.width, m.height);
        // GNOME inserts new backgrounds at the bottom of this group. Only
        // repair ordering when a native background really is above our layer.
        const base = Main.layoutManager._bgManagers?.[m.index]?.backgroundActor;
        if (base?.get_parent() === group && group.get_children().indexOf(base) >
            group.get_children().indexOf(actor))
            group.set_child_above_sibling(actor, base);
    }

    _disconnect(c) {
        if (this._client !== c)
            return;
        this._client = null;
        if (c.timer)
            GLib.Source.remove(c.timer);
        if (c.watchdog)
            GLib.Source.remove(c.watchdog);
        if (c.batches && c.last > c.since) {
            const fps = c.batches * 1e6 / (c.last - c.since);
            const latency = c.latency / (1000 * c.batches);
            console.log('VoidEye: ' + c.batches + ' batches after warm-up, ' +
                fps.toFixed(1) + ' Hz, mean request to upload ' + latency.toFixed(1) + ' ms');
        }
        c.cancel.cancel();
        close(c.conn);
        c.bytes = null;
        for (const screen of this._screens.values())
            screen.actor.destroy();
        this._screens.clear();
        for (const mirror of this._mirrors)
            this._syncMirror(mirror);
    }

    disable() {
        this._enabled = false;
        this._query?.cancel();
        this._query = null;
        if (this._client)
            this._disconnect(this._client);
        this._injections?.clear();
        this._injections = null;
        for (const mirror of this._mirrors)
            mirror.base.disconnect(mirror.signal);
        this._mirrors.clear();
        for (const [object, id] of this._signals)
            object.disconnect(id);
        this._signals = [];
        if (this._service) {
            if (this._incoming)
                this._service.disconnect(this._incoming);
            this._incoming = 0;
            this._service.stop();
            this._service.close();
            this._service = null;
        }
        if (this._file) {
            try {
                const info = this._file.query_info('unix::mode,unix::inode', noFollow, null);
                if ((info.get_attribute_uint32('unix::mode') & 0o170000) === 0o140000 &&
                    info.get_attribute_uint64('unix::inode') === this._inode)
                    this._file.delete(null);
            } catch (_) { /* absent or replaced */ }
            this._file = null;
            this._inode = null;
        }
    }
}
