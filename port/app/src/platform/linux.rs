//! X11 desktop surface. Refuses unsupported WMs/desktop managers instead of
//! substituting a borderless on-top window. No grabs, capture or input devices.
use super::DesktopInput;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use voideye_core::contracts::MonitorInfo;
use winit::platform::x11::{WindowAttributesExtX11, WindowType};
use winit::window::{Window, WindowAttributes};
use x11rb::connection::Connection;
use x11rb::protocol::shape::{ConnectionExt as ShapeExt, SK, SO};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ClipOrdering, ConnectionExt, EventMask, KeyButMask,
    MapState, PropMode, Window as Xid,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::NONE;

type ResultX<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    format!("X11: {e}")
}

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        _NET_SUPPORTED, _NET_SUPPORTING_WM_CHECK, _NET_CLIENT_LIST_STACKING,
        _NET_WM_WINDOW_TYPE, _NET_WM_WINDOW_TYPE_DESKTOP, _NET_WM_STATE,
        _NET_WM_STATE_BELOW, _NET_WM_STATE_SKIP_TASKBAR, _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_DESKTOP, _NET_ACTIVE_WINDOW, _NET_WM_STATE_FULLSCREEN, WM_PROTOCOLS, WM_TAKE_FOCUS,
    }
}

#[derive(Clone, Copy)]
struct Attachment {
    root: Xid,
    outer: Xid,
    check_at: Instant,
    was_down: bool,
    armed: bool,
}

struct X11 {
    conn: RustConnection,
    a: Atoms,
    windows: HashMap<Xid, Attachment>,
}
thread_local! { static STATE: RefCell<Option<X11>> = const { RefCell::new(None) }; }

fn x11<T>(f: impl FnOnce(&mut X11) -> ResultX<T>) -> ResultX<T> {
    STATE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let (conn, _) = RustConnection::connect(None).map_err(err)?;
            let a = Atoms::new(&conn).map_err(err)?.reply().map_err(err)?;
            *slot = Some(X11 {
                conn,
                a,
                windows: HashMap::new(),
            });
        }
        f(slot.as_mut().expect("initialized above"))
    })
}

fn xid(w: &Window) -> ResultX<Xid> {
    match w.window_handle().map_err(err)?.as_raw() {
        RawWindowHandle::Xlib(h) => u32::try_from(h.window).map_err(err),
        RawWindowHandle::Xcb(h) => Ok(h.window.get()),
        _ => Err("Wallpaper requires a native X11 window; use --preview on Wayland.".into()),
    }
}

impl X11 {
    fn prop(&self, win: Xid, key: Atom, ty: impl Into<Atom>) -> ResultX<Vec<u32>> {
        let r = self
            .conn
            .get_property(false, win, key, ty.into(), 0, 16384)
            .map_err(err)?
            .reply()
            .map_err(err)?;
        if r.bytes_after != 0 {
            return Err("X11 property too large to inspect safely".into());
        }
        Ok(r.value32().map(Iterator::collect).unwrap_or_default())
    }
    fn wm(&self, root: Xid) -> ResultX<()> {
        let a = &self.a;
        let check = self.prop(root, a._NET_SUPPORTING_WM_CHECK, AtomEnum::WINDOW)?;
        let wm = check
            .first()
            .copied()
            .filter(|w| *w != NONE && *w != root)
            .ok_or("No EWMH window manager; wallpaper refused. Use --preview.")?;
        if self.prop(wm, a._NET_SUPPORTING_WM_CHECK, AtomEnum::WINDOW)? != [wm] {
            return Err("Stale EWMH window manager; wallpaper refused.".into());
        }
        let supported = self.prop(root, a._NET_SUPPORTED, AtomEnum::ATOM)?;
        if ![
            a._NET_CLIENT_LIST_STACKING,
            a._NET_WM_WINDOW_TYPE,
            a._NET_WM_WINDOW_TYPE_DESKTOP,
            a._NET_WM_STATE,
            a._NET_WM_STATE_BELOW,
            a._NET_WM_STATE_SKIP_TASKBAR,
            a._NET_WM_STATE_SKIP_PAGER,
            a._NET_WM_DESKTOP,
        ]
        .iter()
        .all(|atom| supported.contains(atom))
        {
            return Err(
                "Window manager lacks verifiable EWMH desktop/stacking hints; use --preview."
                    .into(),
            );
        }
        Ok(())
    }
    fn geometry(&self, w: Xid, root: Xid) -> ResultX<(i32, i32, i32, i32)> {
        let g = self
            .conn
            .get_geometry(w)
            .map_err(err)?
            .reply()
            .map_err(err)?;
        let p = self
            .conn
            .translate_coordinates(w, root, 0, 0)
            .map_err(err)?
            .reply()
            .map_err(err)?;
        Ok((
            i32::from(p.dst_x),
            i32::from(p.dst_y),
            i32::from(g.width),
            i32::from(g.height),
        ))
    }
    fn stacking(&self, root: Xid, w: Xid, must_be_mapped: bool) -> ResultX<()> {
        let a = &self.a;
        let clients = self.prop(root, a._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW)?;
        let position = clients.iter().position(|id| *id == w);
        if must_be_mapped && position.is_none() {
            return Err("Window manager has not accepted the desktop surface".into());
        }
        let area = self.geometry(w, root)?;
        for (i, &id) in clients.iter().enumerate() {
            if id == w || self.windows.contains_key(&id) {
                continue;
            }
            let role = self.prop(id, a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM)?;
            if role.first() == Some(&a._NET_WM_WINDOW_TYPE_DESKTOP) {
                let b = self.geometry(id, root)?;
                if intersects(area, b) {
                    return Err("A desktop manager already owns this monitor (possibly icons). VoidEye will not cover or replace it. Use --preview.".into());
                }
            } else if position.is_some_and(|p| i < p) {
                return Err("Window manager did not place VoidEye below other clients.".into());
            }
        }
        Ok(())
    }
    fn empty_frame(&self, w: Xid, root: Xid) -> ResultX<Xid> {
        // Only the root child can intercept the input of underlying applications.
        // Intermediate wrapper windows *within* an empty outer frame are harmless.
        let mut cur = w;
        for _ in 0..12 {
            let tree = self
                .conn
                .query_tree(cur)
                .map_err(err)?
                .reply()
                .map_err(err)?;
            if tree.parent == root || cur == w {
                let rects = self
                    .conn
                    .shape_get_rectangles(cur, SK::INPUT)
                    .map_err(err)?
                    .reply()
                    .map_err(err)?;
                if rects
                    .rectangles
                    .iter()
                    .any(|r| r.width != 0 && r.height != 0)
                {
                    return Err(format!("X11 window {cur:#x} (client={w:#x}) has a nonempty input region {:?}; refusing a potentially input-catching wallpaper.", rects.rectangles.iter().take(2).collect::<Vec<_>>()));
                }
            }
            if tree.parent == root {
                return Ok(cur);
            }
            if tree.parent == NONE || tree.parent == cur {
                break;
            }
            cur = tree.parent;
        }
        Err("Could not verify an input-transparent desktop surface".into())
    }
    // These are per-client event subscriptions, not edits to another client's
    // window or input region. The WM remains responsible for its own frame.
    fn watch(&self, w: Xid, outer: Xid) -> ResultX<()> {
        for id in [w, outer] {
            self.conn
                .shape_select_input(id, true)
                .map_err(err)?
                .check()
                .map_err(err)?;
            self.conn
                .change_window_attributes(
                    id,
                    &ChangeWindowAttributesAux::new()
                        .event_mask(EventMask::STRUCTURE_NOTIFY | EventMask::FOCUS_CHANGE),
                )
                .map_err(err)?
                .check()
                .map_err(err)?;
        }
        Ok(())
    }

    fn verify_focus(&self, w: Xid, outer: Xid) -> ResultX<()> {
        let focus = self
            .conn
            .get_input_focus()
            .map_err(err)?
            .reply()
            .map_err(err)?
            .focus;
        if focus == w || focus == outer {
            return Err("A no-input wallpaper surface acquired focus; stopped to protect desktop interaction.".into());
        }
        Ok(())
    }

    fn stop(&mut self, w: Xid) {
        if let Some(record) = self.windows.remove(&w) {
            // These requests affect our own wallpaper and our own event selection.
            // Never change a WM frame's shape, grab or visibility.
            let _ = self.conn.unmap_window(w).map(|p| p.check());
            for id in [w, record.outer] {
                let _ = self.conn.shape_select_input(id, false).map(|p| p.check());
                let _ = self
                    .conn
                    .change_window_attributes(
                        id,
                        &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
                    )
                    .map(|p| p.check());
            }
            let _ = self.conn.flush();
        }
    }

    fn drain_guard_events(&mut self) -> ResultX<()> {
        // React to a changed input/bounding shape, a new frame, or focus
        // changes without waiting two seconds for the periodic audit. Bound
        // event processing so a busy WM cannot keep the render loop spinning.
        let now = Instant::now();
        for _ in 0..64 {
            let Some(event) = self.conn.poll_for_event().map_err(err)? else {
                return Ok(());
            };
            let affected = match event {
                Event::ShapeNotify(e) => e.affected_window,
                Event::ReparentNotify(e) => e.window,
                Event::ConfigureNotify(e) => e.window,
                Event::UnmapNotify(e) => e.window,
                Event::DestroyNotify(e) => e.window,
                Event::FocusIn(e) => e.event,
                _ => continue,
            };
            for (&client, record) in &mut self.windows {
                if affected == client || affected == record.outer {
                    record.check_at = now;
                }
            }
        }
        // If the queue is busy, do the safety audit now rather than delay it.
        for record in self.windows.values_mut() {
            record.check_at = now;
        }
        Ok(())
    }

    fn prepare(&self, w: Xid, root: Xid) -> ResultX<()> {
        let c = &self.conn;
        let a = &self.a;
        self.wm(root)?;
        self.stacking(root, w, false)?;
        let initial = c
            .get_window_attributes(w)
            .map_err(err)?
            .reply()
            .map_err(err)?;
        if initial.map_state != MapState::UNMAPPED || initial.override_redirect {
            return Err("Refusing to attach a visible or unmanaged X11 window".into());
        }
        let v = c.shape_query_version().map_err(err)?.reply().map_err(err)?;
        if (v.major_version, v.minor_version) < (1, 1) {
            return Err("X11 SHAPE 1.1 is required for input-transparent wallpapers.".into());
        }
        c.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, w, 0, 0, &[])
            .map_err(err)?
            .check()
            .map_err(err)?;
        for (key, ty, values) in [
            (
                a._NET_WM_WINDOW_TYPE,
                u32::from(AtomEnum::ATOM),
                vec![a._NET_WM_WINDOW_TYPE_DESKTOP],
            ),
            (
                a._NET_WM_STATE,
                AtomEnum::ATOM.into(),
                vec![
                    a._NET_WM_STATE_BELOW,
                    a._NET_WM_STATE_SKIP_TASKBAR,
                    a._NET_WM_STATE_SKIP_PAGER,
                ],
            ),
            (a._NET_WM_DESKTOP, AtomEnum::CARDINAL.into(), vec![u32::MAX]),
        ] {
            c.change_property32(PropMode::REPLACE, w, key, ty, &values)
                .map_err(err)?
                .check()
                .map_err(err)?;
        }
        // ICCCM no-input model: InputHint=false AND no WM_TAKE_FOCUS protocol.
        let mut hints = self.prop(w, AtomEnum::WM_HINTS.into(), AtomEnum::WM_HINTS)?;
        hints.resize(9, 0);
        hints[0] |= 1;
        hints[1] = 0;
        c.change_property32(
            PropMode::REPLACE,
            w,
            AtomEnum::WM_HINTS,
            AtomEnum::WM_HINTS,
            &hints,
        )
        .map_err(err)?
        .check()
        .map_err(err)?;
        let mut protocols = self.prop(w, a.WM_PROTOCOLS, AtomEnum::ATOM)?;
        protocols.retain(|p| *p != a.WM_TAKE_FOCUS);
        c.change_property32(
            PropMode::REPLACE,
            w,
            a.WM_PROTOCOLS,
            AtomEnum::ATOM,
            &protocols,
        )
        .map_err(err)?
        .check()
        .map_err(err)?;
        c.flush().map_err(err)
    }
}

fn intersects(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

pub fn validate_session() -> ResultX<()> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|s| !s.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"));
    if wayland {
        return Err("Wayland wallpaper needs a native compositor integration. XWayland cannot place a safe desktop layer; use --preview (local pointer only).".into());
    }
    if !std::env::var_os("DISPLAY").is_some_and(|s| !s.is_empty()) {
        return Err("No X11 DISPLAY. Use a graphical X11 session or the headless renderer.".into());
    }
    x11(|x| {
        let rooms = &x.conn.setup().roots;
        if rooms.is_empty() {
            return Err("No X11 screens".into());
        }
        // On multi-screen X11 the selected monitor's root is validated again in attach().
        if rooms.iter().any(|s| x.wm(s.root).is_ok()) {
            Ok(())
        } else {
            x.wm(rooms[0].root)
        }
    })
}

pub fn attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs
        .with_visible(false)
        .with_active(false)
        .with_decorations(false)
        .with_override_redirect(false)
        .with_x11_window_type(vec![WindowType::Desktop])
}

pub fn attach(window: &Window) -> ResultX<()> {
    validate_session()?;
    let w = xid(window)?;
    x11(|x| {
        let root = x
            .conn
            .get_geometry(w)
            .map_err(err)?
            .reply()
            .map_err(err)?
            .root;
        x.prepare(w, root)?;
        // winit tracks visibility internally: mapping solely through x11rb makes
        // its first VisibilityNotify unmap the window. Keep the bounding region empty
        // during winit's MapRaised request; reveal only after checking the actual stack.
        x.conn
            .shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::UNSORTED, w, 0, 0, &[])
            .map_err(err)?
            .check()
            .map_err(err)?;
        window.set_visible(true);
        let result = (|| {
            let until = Instant::now() + Duration::from_millis(750);
            loop {
                let attrs = x
                    .conn
                    .get_window_attributes(w)
                    .map_err(err)?
                    .reply()
                    .map_err(err)?;
                if attrs.map_state == MapState::VIEWABLE
                    && x.prop(root, x.a._NET_CLIENT_LIST_STACKING, AtomEnum::WINDOW)?
                        .contains(&w)
                {
                    break;
                }
                if Instant::now() >= until {
                    return Err(
                        "Window manager did not accept the wallpaper; use --preview.".into(),
                    );
                }
                std::thread::sleep(Duration::from_millis(12));
            }
            x.stacking(root, w, true)?;
            // A reparenting WM may subscribe to ShapeNotify only after it has
            // managed the client; resend the same empty region on OUR window and
            // give it time to mirror it. Never write properties on the WM frame.
            x.conn
                .shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, w, 0, 0, &[])
                .map_err(err)?
                .check()
                .map_err(err)?;
            let shape_deadline = Instant::now() + Duration::from_millis(450);
            let outer = loop {
                match x.empty_frame(w, root) {
                    Ok(frame) => break frame,
                    Err(e) if Instant::now() >= shape_deadline => return Err(e),
                    Err(_) => std::thread::sleep(Duration::from_millis(12)),
                }
            };
            x.watch(w, outer)?;
            x.verify_focus(w, outer)?;
            // Restore the default visual bounds only. INPUT remains explicitly empty.
            x.conn
                .shape_mask(SO::SET, SK::BOUNDING, w, 0, 0, NONE)
                .map_err(err)?
                .check()
                .map_err(err)?;
            x.stacking(root, w, true)?;
            let final_outer = x.empty_frame(w, root)?;
            if final_outer != outer {
                return Err("WM replaced the frame during X11 wallpaper activation.".into());
            }
            x.verify_focus(w, final_outer)?;
            let mask = x
                .conn
                .query_pointer(root)
                .map_err(err)?
                .reply()
                .map_err(err)?
                .mask;
            // Do not turn a button already held during startup into the first wallpaper click.
            x.windows.insert(
                w,
                Attachment {
                    root,
                    outer: final_outer,
                    // Force a new audit on the first poll, after the WM has
                    // processed the visual BOUNDING restoration event.
                    check_at: Instant::now(),
                    was_down: mask.contains(KeyButMask::BUTTON1),
                    armed: false,
                },
            );
            Ok(())
        })();
        if result.is_err() {
            let _ = x.conn.unmap_window(w).map(|p| p.check());
            let _ = x.conn.flush();
        }
        result
    })
}

/// Only a mapped, active EWMH fullscreen client covering this output pauses it.
/// No window titles, PID tracking, raw input or compositor configuration.
pub(crate) fn fullscreen_on_output(window: &Window, monitor: &MonitorInfo) -> bool {
    let Ok(w) = xid(window) else { return false };
    x11(|x| {
        let root = x.windows.get(&w).ok_or("Unattached surface")?.root;
        let ids = x.prop(root, x.a._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)?;
        let Some(&id) = ids.first() else { return Ok(false) };
        if id == NONE || id == root || x.windows.contains_key(&id) { return Ok(false); }
        if !x.prop(id, x.a._NET_WM_STATE, AtomEnum::ATOM)?.contains(&x.a._NET_WM_STATE_FULLSCREEN) {
            return Ok(false);
        }
        if x.conn.get_window_attributes(id).map_err(err)?.reply().map_err(err)?.map_state != MapState::VIEWABLE {
            return Ok(false);
        }
        Ok(super::linux_power::covers_output(x.geometry(id,root)?, (monitor.left, monitor.top, monitor.width, monitor.height)))
    }).unwrap_or(false) // target may have disappeared between EWMH requests
}

pub(crate) fn audit_paused(window: &Window) { let _ = poll_impl(window, None); }
pub fn poll(window: &Window, monitor: &MonitorInfo) -> DesktopInput {
    poll_impl(window, Some(monitor))
}
fn poll_impl(window: &Window, monitor: Option<&MonitorInfo>) -> DesktopInput {
    let suppressed = DesktopInput {
        pointer: None,
        left_down: false,
        suppress_click: true,
    };
    let Ok(w) = xid(window) else {
        return suppressed;
    };
    x11(|x| {
        x.drain_guard_events()?;
        let mut record = *x.windows.get(&w).ok_or("Unattached surface")?;
        let root = record.root;
        if Instant::now() >= record.check_at {
            x.wm(root)?;
            x.stacking(root, w, true)?;
            let outer = x.empty_frame(w, root)?;
            x.verify_focus(w, outer)?;
            if outer != record.outer {
                return Err("WM changed the wallpaper frame; stopped before reattaching.".into());
            }
            record.check_at = Instant::now() + Duration::from_secs(2);
        }
        // While paused retain the click-through/WM safety audit, not the user's pointer.
        let Some(monitor) = monitor else {
            record.armed = false;
            record.was_down = true; // require a new release before any click can arm
            x.windows.insert(w, record);
            return Ok(suppressed);
        };
        let p = x
            .conn
            .query_pointer(root)
            .map_err(err)?
            .reply()
            .map_err(err)?;
        if !p.same_screen {
            return Ok(suppressed);
        }
        // QueryPointer already runs for animation; an immediate hit on our
        // supposedly click-through root child is strong contrary evidence.
        // Never translate that hit into animation input or try to replay it.
        if p.child != NONE && x.windows.values().any(|a| a.root == root && a.outer == p.child) {
            return Err("Wallpaper frame intercepted the X11 pointer; stopped to protect desktop interaction.".into());
        }
        let (px, py) = (i32::from(p.root_x), i32::from(p.root_y));
        let on_monitor = (i64::from(px) - i64::from(monitor.left)).ge(&0)
            && (i64::from(px) - i64::from(monitor.left)) < i64::from(monitor.width)
            && (i64::from(py) - i64::from(monitor.top)).ge(&0)
            && (i64::from(py) - i64::from(monitor.top)) < i64::from(monitor.height);
        let down = p.mask.contains(KeyButMask::BUTTON1);
        // Only a new press on the actual root is eligible. No foreground app,
        // panel, file manager, popup, icon or settings-window click is consumed.
        let root_hit = p.child == NONE && on_monitor;
        let armed = down && if record.was_down { record.armed } else { root_hit };
        record.was_down = down;
        record.armed = armed;
        x.windows.insert(w, record);
        Ok(DesktopInput {
            pointer: Some([px, py]),
            left_down: down,
            suppress_click: !root_hit || (down && !armed),
        })
    })
    .unwrap_or_else(|e| {
        STATE.with(|slot| {
            if let Some(x) = slot.borrow_mut().as_mut() {
                if x.windows.contains_key(&w) {
                    x.stop(w);
                    eprintln!("Wallpaper stopped: {e}");
                }
            }
        });
        suppressed
    })
}

/// Only valid for an attached wallpaper; preview never invokes this.
pub fn healthy(window: &Window) -> bool {
    let Ok(w) = xid(window) else {
        return false;
    };
    STATE.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|x| x.windows.contains_key(&w))
    })
}

pub fn detach(window: &Window) {
    if let Ok(w) = xid(window) {
        STATE.with(|slot| {
            if let Some(x) = slot.borrow_mut().as_mut() {
                x.stop(w);
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_desktops() {
        assert!(intersects((-200, 0, 500, 500), (0, 0, 100, 100)));
        assert!(!intersects((-200, 0, 200, 500), (0, 0, 100, 100)));
        assert!(!intersects((0, -200, 500, 200), (0, 0, 100, 100)));
    }
}
