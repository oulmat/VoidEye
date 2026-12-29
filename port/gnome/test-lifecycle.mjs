// Run the actual tick and cleanup logic with a fake Shell scene and async socket.
// This checks ownership and visibility decisions, not GJS or Mutter rendering.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
const root = new URL('./voideye@oulmat.github.io/', import.meta.url);
const wire = await import('data:text/javascript;base64,' +
    (await fs.readFile(new URL('wire.js', root))).toString('base64'));
const source = (await fs.readFile(new URL('extension.js', root), 'utf8'))
    .replace(/^import .*$/gm, '').replace('export default class', 'return class');

const group = {children: [], add_child(a) { this.children.push(a); }};
class Actor {
    constructor(opts) { Object.assign(this, opts); }
    set_position(x, y) { this.xyz = [x, y]; }
    set_size(w, h) { this.size = [w, h]; }
    get_parent() { return group; }
    set(props) { Object.assign(this, props); }
    connect() {}
    destroy() { group.children.splice(group.children.indexOf(this), 1); }
}
class Base extends Actor {}
let hit = new Base();
const global = {get_pointer: () => [-1, 150], stage: {get_actor_at_pos: () => hit}};
const layoutManager = {_backgroundGroup: group, monitors: [
    {index: 0, x: -1280, y: 0, width: 1280, height: 720, geometry_scale: 1.5},
    {index: 1, x: 0, y: 0, width: 1280, height: 800, geometry_scale: 2},
]};
const Main = {layoutManager, sessionMode: {}, overview: {}, modalCount: 0};
let now = 0;
const GLib = {IOCondition: {}, Source: {remove() {}}, timeout_add: () => 1,
    get_monotonic_time: () => now += 1000};
const mocks = {...wire, Main, GLib, global, console: {log() {}}, Extension: class {},
    Gio: {FileQueryInfoFlags: {}}, Meta: {BackgroundActor: Base},
    Clutter: {Actor, PickMode: {}, ContentGravity: {}, EventType: {BUTTON_PRESS: 1}, EVENT_PROPAGATE: false},
    St: {ImageContent: {new_with_preferred_size: () => ({})}}};
const Bridge = Function(...Object.keys(mocks), source)(...Object.values(mocks));
const bridge = new Bridge();
let onRead = () => {};
let states = [0, 0];
let sent;
const stream = {
    write_all_async(b, _pri, _cancel, cb) { sent = b; cb(this); },
    write_all_finish() { return [true, sent.length]; },
    read_bytes_async(_n, _pri, _cancel, cb) { onRead(); cb(this); },
    read_bytes_finish() {
        const b = Buffer.alloc(wire.RESPONSE);
        b.write('VER3');
        b.set(sent.slice(4, 7), 4);
        b.writeUInt32LE(16666, 8);
        states.forEach((state, i) => {
            if (state) b[16 + i * 8] = state;
            else { b[12 + i * 8] = 128; b[14 + i * 8] = 72; }
        });
        return {get_data: () => b, get_size: () => b.length};
    },
};
const conn = {get_socket: () => ({condition_check: () => 0}),
    get_input_stream: () => stream, get_output_stream: () => stream, close_async() {}};
const c = {conn, bytes: {new_from_bytes() {}}, cancel: {cancel() {}},
    serial: 0, first: true, batches: 0, latency: 0};
let uploads = 0;
Object.assign(bridge, {_client: c, _layout: 1, _screens: new Map(), _mirrors: new Set(),
    _names: new Map(), _schedule() {}, _upload() { uploads++; }});
const tick = () => bridge._tick(c);
const press = {type: () => 1, get_button: () => 1, get_coords: () => [-1, 150]};
assert.equal(bridge._capturePress(press), false);
await tick();
assert.equal(sent[16], 1);
assert.equal(sent[96], 0);
assert.equal(Buffer.from(sent).readInt16LE(92), 0);
assert.equal(c.press, null);
const [a, b] = group.children;
assert.equal(a.reactive, false);
assert.deepEqual(a.size, [1280, 720]);
assert.equal(uploads, 2);
// Overview must occupy the same parent allocation as the native image.
mocks.Clutter.BinLayout = class {};
mocks.Clutter.ActorAlign = {FILL: 0};
group.layout_manager = new mocks.Clutter.BinLayout();
const base = new Base();
group.insert_child_above = (actor, sibling) => {
    assert.equal(sibling, base);
    group.children.push(actor);
};
const mirror = {base, index: 0};
bridge._syncMirror(mirror);
assert.equal(mirror.actor.content, a.content);
assert.equal(mirror.actor.x_expand && mirror.actor.y_expand, true);
assert.equal(mirror.actor.reactive, false);
mirror.actor.destroy();
for (const mode of ['modal', 'overview', 'application']) {
    Main.modalCount = Number(mode === 'modal');
    Main.overview.visible = mode === 'overview';
    hit = mode === 'application' ? {get_parent: () => null} : new Base();
    bridge._capturePress(press);
    await tick();
    if (mode === 'application') {
        assert.equal(sent[16], 0);
        assert.equal(Buffer.from(sent).readInt16LE(12), 1918);
        assert.equal(Buffer.from(sent).readInt16LE(92), 0);
    } else assert.deepEqual([...sent.slice(12, 17)], [255, 255, 255, 255, 0]);
    assert.deepEqual(group.children, [a, b]);
}
states = [1, 1];
Main.sessionMode.isLocked = true;
await tick();
assert.equal(sent[7], 1);
assert.deepEqual(group.children, [a, b]);
Main.sessionMode.isLocked = false;
states = [2, 0];
onRead = () => bridge._layout++;
await tick();
assert.deepEqual(group.children, [a, b]);
assert.equal(uploads, 8);
onRead = () => {};
await tick();
assert.deepEqual(group.children, [b]);
bridge._disconnect(c);
assert.deepEqual(group.children, []);
assert.equal(bridge._client, null);
console.log('PASS: actor continuity, modal input suppression, lock, stale batch, selection and teardown');
