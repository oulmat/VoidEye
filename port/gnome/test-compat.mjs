import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
const root = new URL('./voideye@oulmat.github.io/', import.meta.url);
const src = await fs.readFile(new URL('compat.js', root));
const {isWaylandSession, uploader, recoverStaleSocket} = await import('data:text/javascript;base64,' + src.toString('base64'));
assert.equal(isWaylandSession({is_wayland_compositor: () => true}, 'x11'), true);
assert.equal(isWaylandSession({is_wayland_compositor: () => false}, 'wayland'), false);
assert.equal(isWaylandSession({}, 'wayland'), true);
for (const type of ['x11', '', null, undefined, 'tty'])
    assert.equal(isWaylandSession({}, type), false);
const metadata = JSON.parse(await fs.readFile(new URL('metadata.json', root), 'utf8'));
assert.deepEqual(metadata['shell-version'], ['45', '46', '47', '48', '49', '50', '51']);
assert.equal(metadata.version, 4);
assert.equal(metadata.uuid, 'voideye@oulmat.github.io');
console.log('PASS: old Mutter predicate, GNOME 51 Wayland-only fallback, fail-closed unknown session, metadata for all supported majors');

class Image {
    set_bytes(...args) { this.args = args; }
    static new_with_preferred_size() {}
}
const stage = {context: {get_backend: () => ({get_cogl_context: () => 'context'})}};
for (const legacy of [true, false]) {
    class Content extends Image {}
    const image = new Content();
    const upload = uploader({ImageContent: Content}, legacy ? {Image} : {},
        {PixelFormat: {RGBA_8888_PRE: 1}}, stage);
    upload(image, 'slice', {w: 129, h: 72, pitch: 768});
    assert.deepEqual(image.args, [...legacy ? [] : ['context'], 'slice', 1, 129, 72, 768]);
}
assert.throws(() => uploader({}, {}, {}, stage));
console.log('PASS: inherited Clutter and explicit St context upload, padded rows');

// Only the confirmed stale, same-user unchanged socket is eligible for recovery.
const uid = 1000;
const info = (mode, owner = uid, inode = '42', dev = '1') => ({
    get_attribute_uint32: k => k === 'unix::uid' ? owner : mode,
    get_attribute_as_string: k => k === 'unix::inode' ? inode : dev,
});
function probeCase({socket = info(0o140600), after = socket, dir = info(0o040700), afterDir = dir, error = 'refused'} = {}) {
    let removed = 0, calls = 0, dirCalls = 0;
    const file = {query_info: () => (++calls === 1 ? socket : after), delete: () => {removed++; return true;}};
    const directory = {query_info: () => (++dirCalls === 1 ? dir : afterDir)};
    const Gio = {
        FileQueryInfoFlags: {NOFOLLOW_SYMLINKS: 1}, SocketFamily: {UNIX: 1}, SocketType: {STREAM: 1}, SocketProtocol: {DEFAULT: 0},
        io_error_quark: () => 1, IOErrorEnum: {CONNECTION_REFUSED: 'refused'},
        Socket: {new: () => ({set_blocking: b => assert.equal(b, false), close() {}, connect() {
            if (error) throw {matches: (_q, kind) => error === kind};
        }})},
    };
    const result = recoverStaleSocket(Gio, file, directory, {}, uid);
    assert.equal(removed, Number(result));
    return result;
}
assert.equal(probeCase(), true);
for (const opts of [{error: null}, {error: 'pending'}, {error: 'permission'},
    {socket: info(0o100600)}, {socket: info(0o120777)}, {socket: info(0o140600, 1001)},
    {dir: info(0o040777)}, {after: info(0o140600, uid, '43')},
    {after: info(0o140600, uid, '42', '2')}, {afterDir: info(0o040700, uid, '55')}])
    assert.equal(probeCase(opts), false);
console.log('PASS: stale socket only, no deletion of live/pending/foreign/changed paths or unsafe directory');
