// Mutter 50 removed the X11 compositor and the old Meta predicate.
// Keep the native predicate authoritative on older Shell versions.
// On newer Wayland-only Shells, refuse a missing or unexpected session type.
export function isWaylandSession(meta, sessionType) {
    if (typeof meta.is_wayland_compositor === 'function')
        return meta.is_wayland_compositor() === true;
    return sessionType === 'wayland';
}

// Shell 45–47 inherits Clutter.Image. Shell 48+ owns the St upload API.
export function uploader(St, Clutter, Cogl, stage) {
    const prototype = St.ImageContent?.prototype;
    if (!St.ImageContent?.new_with_preferred_size || !prototype?.set_bytes)
        throw new Error('Unsupported GNOME image content API');
    const legacy = Clutter.Image && prototype instanceof Clutter.Image;
    const context = legacy ? [] : [stage.context?.get_backend()?.get_cogl_context()];
    if (!legacy && !context[0])
        throw new Error('No Shell Cogl context');
    return (image, bytes, frame) => {
        // Authored output is opaque. Avoid a CPU premultiplication pass.
        if (image.set_bytes(...context, bytes, Cogl.PixelFormat.RGBA_8888_PRE,
            frame.w, frame.h, frame.pitch) === false)
            throw new Error('GNOME texture upload failed');
    };
}

// Called once, only after this extension's own bind reports ADDRESS_IN_USE.
// A live listener, a pending non-blocking connect, a replacement inode, and
// all other ambiguous errors fail closed. No unrelated files are removed.
export function recoverStaleSocket(Gio, file, directory, address, uid) {
    const attrs = 'unix::uid,unix::mode,unix::device,unix::inode';
    const inspect = f => f.query_info(attrs, Gio.FileQueryInfoFlags.NOFOLLOW_SYMLINKS, null);
    const identity = i => [i.get_attribute_as_string('unix::device'), i.get_attribute_as_string('unix::inode')];
    const same = (a,b) => identity(a).every((v,i) => v && v === identity(b)[i]);
    const owned = (i,type) => i.get_attribute_uint32('unix::uid') === uid &&
        (i.get_attribute_uint32('unix::mode') & 0o170000) === type;
    const privateDir = i => owned(i, 0o040000) && !(i.get_attribute_uint32('unix::mode') & 0o077);
    try {
        const beforeDir = inspect(directory), before = inspect(file);
        if (!privateDir(beforeDir) || !owned(before, 0o140000)) return false;
        let refused = false;
        const probe = Gio.Socket.new(Gio.SocketFamily.UNIX, Gio.SocketType.STREAM, Gio.SocketProtocol.DEFAULT);
        try {
            probe.set_blocking(false);
            probe.connect(address, null);
        } catch (e) {
            refused = Boolean(e.matches?.(Gio.io_error_quark(), Gio.IOErrorEnum.CONNECTION_REFUSED));
        } finally {
            try { probe.close(); } catch (_) { /* closed */ }
        }
        if (!refused) return false;
        const afterDir = inspect(directory), after = inspect(file);
        if (!privateDir(afterDir) || !owned(after, 0o140000) || !same(beforeDir, afterDir) || !same(before, after)) return false;
        return file.delete(null) === true;
    } catch (_) {
        return false;
    }
}
