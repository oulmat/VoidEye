import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
const root = new URL('./voideye@oulmat.github.io/', import.meta.url);
const src = await fs.readFile(new URL('compat.js', root));
const {isWaylandSession, uploader} = await import('data:text/javascript;base64,' + src.toString('base64'));
assert.equal(isWaylandSession({is_wayland_compositor: () => true}, 'x11'), true);
assert.equal(isWaylandSession({is_wayland_compositor: () => false}, 'wayland'), false);
assert.equal(isWaylandSession({}, 'wayland'), true);
for (const type of ['x11', '', null, undefined, 'tty'])
    assert.equal(isWaylandSession({}, type), false);
const metadata = JSON.parse(await fs.readFile(new URL('metadata.json', root), 'utf8'));
assert.deepEqual(metadata['shell-version'], ['45', '46', '47', '48', '49', '50', '51']);
assert.equal(metadata.version, 3);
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
