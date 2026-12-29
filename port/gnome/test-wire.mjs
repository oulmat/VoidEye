import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
const src = await fs.readFile(new URL('./voideye@oulmat.github.io/wire.js', import.meta.url));
const {request, response, geometry, local, gaze, RESPONSE} =
    await import('data:text/javascript;base64,' + src.toString('base64'));

const left = {x: -1280, y: 120, width: 1280, height: 720, geometry_scale: 1.5};
const right = {x: 0, y: 0, width: 1920, height: 1080, geometry_scale: 2};
assert.deepEqual(local(left, -1, 839), [1918, 1078]);
assert.equal(local(left, 0, 120), null);
assert.deepEqual(local(right, 320, 100), [640, 200]);
assert.deepEqual(gaze(left, 320, 320), [1919, 300]);
assert.deepEqual(gaze(right, -120, 320), [0, 640]);
assert.equal(gaze(left, NaN, 0), null);
const outputs = [
    {...geometry(left), id: 'DP-1', point: [1919, 1079], click: true, fullscreen: false},
    {...geometry(right), id: 'DP-2', point: null, click: false, fullscreen: true},
];
const packet = Buffer.from(request(1, outputs, false));
assert.equal(packet.length, 1288);
assert.equal(packet.subarray(0, 22).toString('hex'), '5645513301000200800738047f073704010444502d31');
assert.equal(packet.subarray(88, 102).toString('hex'), '000f7008ffffffff020444502d32');
assert.throws(() => request(1, outputs, true));
for (const patch of [{w: 0}, {h: 16385}, {point: [1920, 0]}, {point: null},
    {point: [0, -1]}, {id: 'bad name'}, {id: 'a'.repeat(64)}, {fullscreen: true}])
    assert.throws(() => request(1, [{...outputs[0], ...patch}], false));

const good = Buffer.alloc(RESPONSE);
good.write('VER3');
good.writeUInt16LE(1, 4);
good[6] = 2;
good.writeUInt32LE(16666, 8);
good.writeUInt16LE(1919, 12);
good.writeUInt16LE(1080, 14);
good.writeUInt16LE(3840, 20);
good.writeUInt16LE(2160, 22);
const {frames} = response(good, 1, outputs);
assert.equal(frames[0].pitch, 7680);
assert.equal(frames[1].offset, 7680 * 1080);
assert.equal(frames[1].length, 3840 * 2160 * 4);
assert.throws(() => response(good, 2, outputs));
assert.throws(() => response(good.subarray(0, 139), 1, outputs));
for (const i of [0, 5, 6, 7, 11, 13, 15, 16, 20, 23, 24, 139]) {
    const bad = Buffer.from(good);
    bad[i] = 255;
    assert.throws(() => response(bad, 1, outputs));
}
const huge = Buffer.from(good);
huge.writeUInt16LE(8192, 20);
huge.writeUInt16LE(8192, 22);
assert.throws(() => response(huge, 1, [outputs[0], {w: 8192, h: 8192}]));
good.fill(0, 12);
good[16] = 1;
good[24] = 2;
assert.deepEqual(response(good, 1, outputs).frames.map(f => f.state), [1, 2]);
console.log('PASS: v3 multi-output geometry, pointer boundaries, stride, serial, states and budget');
