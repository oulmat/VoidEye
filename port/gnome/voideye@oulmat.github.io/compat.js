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
