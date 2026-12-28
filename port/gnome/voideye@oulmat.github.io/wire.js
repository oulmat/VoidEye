// Fixed byte counts; never allocate using an unchecked value from another process.
export const MAX_EDGE = 768;
export const MAX_PIXELS = 360000;
export function request(width, height, point, down, fullscreen) {
    if (![width, height].every(n => Number.isInteger(n) && n > 0 && n <= 16384))
        throw new Error('Unsupported monitor dimensions');
    if (point && (!point.every(Number.isInteger) || point[0] < 0 || point[1] < 0 || point[0] >= width || point[1] >= height))
        throw new Error('Invalid local pointer');
    const b = new Uint8Array(16), v = new DataView(b.buffer);
    b.set([86, 69, 81, 49]); // VEQ1
    v.setUint16(4, width, true); v.setUint16(6, height, true);
    v.setInt16(8, point?.[0] ?? -1, true); v.setInt16(10, point?.[1] ?? -1, true);
    b[12] = Number(Boolean(point && down)) | (Number(Boolean(fullscreen)) << 1);
    return b;
}
export function response(b) {
    if (b.length !== 16 || b[0] !== 86 || b[1] !== 69 || b[2] !== 82 || b[3] !== 49)
        throw new Error('Unknown VoidEye frame protocol');
    const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
    const w = v.getUint16(4, true), h = v.getUint16(6, true), bytes = v.getUint32(8, true);
    const delay = v.getUint16(12, true), state = v.getUint16(14, true);
    if (delay < 40 || delay > 1000 || (state === 1
        ? (w !== 0 || h !== 0 || bytes !== 0)
        : (state !== 0 || !w || !h || Math.max(w,h) > MAX_EDGE || w * h > MAX_PIXELS || bytes !== w * h * 4)))
        throw new Error('Invalid VoidEye frame header');
    return {w, h, bytes, delay, paused: state === 1};
}
