// Mutter 50 removed the X11 compositor and the old Meta predicate.
// Keep the native predicate authoritative on older Shell versions.
// On newer Wayland-only Shells, refuse a missing or unexpected session type.
export function isWaylandSession(meta, sessionType) {
    if (typeof meta.is_wayland_compositor === 'function')
        return meta.is_wayland_compositor() === true;
    return sessionType === 'wayland';
}
