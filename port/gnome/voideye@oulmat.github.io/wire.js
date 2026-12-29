// Little endian control packets only. Pixel storage belongs to the current
// batch until Shell requests the next one.
export const OUTPUTS = 16;
export const CAPACITY = 64 * 1024 * 1024;
export const RESPONSE = 12 + OUTPUTS * 8;

export function geometry(m) {
    const scale = m.geometry_scale ?? 1;
    const w = Math.round(m.width * scale);
    const h = Math.round(m.height * scale);
    if (![w, h].every(v => Number.isInteger(v) && v > 0 && v <= 16384))
        throw new Error('Unsupported monitor geometry');
    return {w, h};
}

export function local(m, x, y) {
    if (!(x >= m.x && y >= m.y && x < m.x + m.width && y < m.y + m.height))
        return null;
    const {w, h} = geometry(m);
    return [Math.floor((x - m.x) * w / m.width), Math.floor((y - m.y) * h / m.height)];
}

// A cursor beyond an output still pulls the eye toward its nearest edge.
export function gaze(m, x, y) {
    if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
    const {w, h} = geometry(m);
    const clamp = (v, max) => Math.max(0, Math.min(max - 1, Math.floor(v)));
    return [clamp((x - m.x) * w / m.width, w), clamp((y - m.y) * h / m.height, h)];
}

export function request(serial, outputs, locked) {
    if (outputs.length > OUTPUTS)
        throw new Error('Too many monitors');
    const b = new Uint8Array(8 + OUTPUTS * 80);
    const v = new DataView(b.buffer);
    b.set([86, 69, 81, 51]);
    v.setUint16(4, serial, true);
    b[6] = outputs.length;
    b[7] = Number(locked);
    outputs.forEach(({w, h, id, point, click, fullscreen}, i) => {
        if (![w, h].every(n => Number.isInteger(n) && n > 0 && n <= 16384) ||
            !/^[!-~]{0,63}$/.test(id) || (click && !point) ||
            (point && (locked || fullscreen || point.length !== 2 || !point.every(Number.isInteger) ||
                point[0] < 0 || point[0] >= w || point[1] < 0 || point[1] >= h)))
            throw new Error('Invalid desktop sample');
        const p = 8 + i * 80;
        v.setUint16(p, w, true);
        v.setUint16(p + 2, h, true);
        v.setInt16(p + 4, point?.[0] ?? -1, true);
        v.setInt16(p + 6, point?.[1] ?? -1, true);
        b[p + 8] = Number(click) | (Number(fullscreen) << 1);
        b[p + 9] = id.length;
        for (let j = 0; j < id.length; j++)
            b[p + 10 + j] = id.charCodeAt(j);
    });
    return b;
}

export function response(b, serial, outputs) {
    const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
    if (b.length !== RESPONSE || v.getUint32(0) !== 0x56455233 ||
        v.getUint16(4, true) !== serial || b[6] !== outputs.length || b[6] > OUTPUTS || b[7])
        throw new Error('Unexpected desktop reply');
    const period = v.getUint32(8, true);
    if (period < 16666 || period > 1000000)
        throw new Error('Invalid period');
    let offset = 0;
    const frames = outputs.map((output, i) => {
        const p = 12 + 8 * i;
        const w = v.getUint16(p, true);
        const h = v.getUint16(p + 2, true);
        const state = v.getUint32(p + 4, true);
        const pitch = 256 * Math.ceil(w / 64);
        const length = pitch * h;
        if (state > 2 || (state ? w || h : !w || !h || w > output.w || h > output.h ||
            Math.max(w, h) > 8192 || offset + length > CAPACITY))
            throw new Error('Invalid frame bounds');
        const frame = {w, h, state, pitch, offset, length};
        offset += length;
        return frame;
    });
    if (b.subarray(12 + b[6] * 8).some(n => n !== 0))
        throw new Error('Invalid reply padding');
    return {period, frames};
}
