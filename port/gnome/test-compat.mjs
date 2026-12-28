import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
const root = new URL('./voideye@oulmat.github.io/', import.meta.url);
const src = await fs.readFile(new URL('compat.js', root));
const {isWaylandSession} = await import('data:text/javascript;base64,' + src.toString('base64'));
assert.equal(isWaylandSession({is_wayland_compositor: () => true}, 'x11'), true);
assert.equal(isWaylandSession({is_wayland_compositor: () => false}, 'wayland'), false);
assert.equal(isWaylandSession({}, 'wayland'), true);
for (const type of ['x11', '', null, undefined, 'tty'])
    assert.equal(isWaylandSession({}, type), false);
const metadata = JSON.parse(await fs.readFile(new URL('metadata.json', root), 'utf8'));
assert.deepEqual(metadata['shell-version'], ['46', '48', '51']);
assert.equal(metadata.version, 2);
assert.equal(metadata.uuid, 'voideye@oulmat.github.io');
console.log('PASS: old Mutter predicate, GNOME 51 Wayland-only fallback, fail-closed unknown session, metadata for all supported majors');
