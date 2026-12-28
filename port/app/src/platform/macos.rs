//! A background-only, click-through AppKit window. Do not call winit's
//! set_visible(true) on this window: that path can make an NSWindow key.
use super::DesktopInput;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;
use voideye_core::contracts::MonitorInfo;
use winit::{
    platform::macos::MonitorHandleExtMacOS,
    window::{Window, WindowAttributes},
};

#[repr(C)]
#[derive(Default)]
struct NativeSample {
    u: f64,
    v: f64,
    valid: u8,
    down: u8,
    suppress: u8,
}
extern "C" {
    fn ve_mac_session() -> i32;
    fn ve_mac_prepare_wallpaper_app() -> i32;
    fn ve_mac_attach(view: *mut c_void, output: u32) -> i32;
    fn ve_mac_show(view: *mut c_void) -> i32;
    fn ve_mac_reveal_state(view: *mut c_void) -> i32;
    fn ve_mac_failure_text(view: *mut c_void, out: *mut u8, capacity: usize);
    fn ve_mac_enable_drawable_timeout(view: *mut c_void) -> i32;
    fn ve_mac_stop_wallpaper(view: *mut c_void);
    #[cfg(target_arch = "x86_64")]
    fn ve_mac_wallpaper_withdrawn(view: *mut c_void) -> i32;
    fn ve_mac_healthy(view: *mut c_void) -> i32;
    fn ve_mac_poll(view: *mut c_void, out: *mut NativeSample);
}

fn checked(code: i32) -> Result<(), String> {
    let what = match code {
        0 => return Ok(()),
        1 => "no logged-in local WindowServer session with an active screen",
        2 => "AppKit must run on its main thread",
        3 => "the wallpaper child is not an accessory process",
        4 => "the native window is missing, visible too early, or not borderless",
        5 => "the selected display is no longer available",
        6 => "there is no safe window level between the wallpaper and Finder icons",
        7 => "AppKit did not accept the requested window frame, level, or click-through policy",
        8 => "the window became key, or could not be ordered without activation",
        10 => "independent WindowServer layer/opacity verification failed",
        11 => "the wallpaper child became active before creating any desktop window",
        12 => "initial hidden application cannot safely be restored without activation",
        13 => "wallpaper must run in its dedicated non-activating helper bundle",
        _ => "AppKit rejected the desktop setup",
    };
    Err(format!(
        "macOS wallpaper unavailable: {what}. Use --preview in a graphical session."
    ))
}

// Keep winit's borrowed handle and its Window alive throughout each synchronous FFI call.
// The bridge checks the main thread and never retains the NSView.
pub(super) fn with_view<T>(window: &Window, f: impl FnOnce(*mut c_void) -> T) -> Result<T, String> {
    let handle = window
        .window_handle()
        .map_err(|e| format!("AppKit view: {e}"))?;
    match handle.as_raw() {
        RawWindowHandle::AppKit(raw) => Ok(f(raw.ns_view.as_ptr())),
        _ => Err("window does not have an AppKit NSView".into()),
    }
}

pub fn validate_session() -> Result<(), String> {
    // SAFETY: accesses read-only Quartz session/display info, no borrowed input.
    checked(unsafe { ve_mac_session() })
}

pub fn prepare_wallpaper_app() -> Result<(), String> {
    checked(unsafe { ve_mac_prepare_wallpaper_app() })
}

/// WGPU Metal configure turns this off. Restore the documented bounded
/// drawable wait on its own CAMetalLayer before acquiring any frame.
/// Missing layer can occur during hidden setup; ambiguity/errors are fatal.
pub fn enable_drawable_timeout(window: &Window) -> Result<bool, String> {
    let code = with_view(window, |view| unsafe { ve_mac_enable_drawable_timeout(view) })?;
    match code {
        0 => Ok(true),
        3 => Ok(false),
        2 => Err("CAMetalLayer timeout setup must run on the AppKit main thread".into()),
        4 => Err("CAMetalLayer bounded nextDrawable timeout is unsupported or could not be enabled".into()),
        5 => Err("AppKit exception while enabling CAMetalLayer drawable timeout".into()),
        6 => Err("Ambiguous CAMetalLayer hierarchy; refusing to modify an unverified layer".into()),
        _ => Err("Could not verify CAMetalLayer drawable timeout".into()),
    }
}

/// Stop the app's own wallpaper only, without invoking key-order/activation.
pub fn stop_wallpaper(window: &Window) {
    let _ = with_view(window, |view| unsafe { ve_mac_stop_wallpaper(view) });
}

/// Intentional order-out proof for Intel while the tail fence is retiring.
#[cfg(target_arch = "x86_64")]
pub fn wallpaper_withdrawn(window: &Window) -> bool {
    with_view(window, |view| unsafe { ve_mac_wallpaper_withdrawn(view) != 0 }).unwrap_or(false)
}

pub fn attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs
        .with_visible(false)
        .with_active(false)
        .with_decorations(false)
        .with_resizable(false)
}

#[allow(dead_code)]
pub fn attach(window: &Window) -> Result<(), String> {
    let monitor = window
        .current_monitor()
        .ok_or("cannot identify target NSScreen")?;
    attach_display(window, monitor.native_id())
}

// Use an explicit CoreGraphics display ID, not winit's virtual pixel coordinates:
// mixed Retina scales need not share one linear virtual-desktop pixel grid.
pub fn attach_display(window: &Window, display: u32) -> Result<(), String> {
    checked(with_view(window, |view| unsafe {
        ve_mac_attach(view, display)
    })?)
}

// Only after all GPU surfaces and attachments have been validated by the caller.
pub fn show(window: &Window) -> Result<(), String> {
    checked(with_view(window, |view| unsafe { ve_mac_show(view) })?)
}

/// Cheap native safety checks on each call; display registry and session are
/// refreshed at most once per second per output. An unsafe window is ordered out.
pub fn healthy(window: &Window) -> bool {
    with_view(window, |view| unsafe { ve_mac_healthy(view) != 0 }).unwrap_or(false)
}

pub fn attachment_error(window: &Window) -> String {
    let mut buffer = [0u8; 512];
    match with_view(window, |view| unsafe {
        ve_mac_failure_text(view, buffer.as_mut_ptr(), buffer.len())
    }) {
        Ok(()) => {
            let len = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
            format!(
                "macOS wallpaper stopped safely: {}",
                String::from_utf8_lossy(&buffer[..len])
            )
        }
        Err(e) => format!("macOS wallpaper stopped safely: {e}"),
    }
}

/// Pending transparent windows must not render frames or act on clicks.
pub fn visible_verified(window: &Window) -> bool {
    with_view(window, |view| unsafe { ve_mac_reveal_state(view) == 3 }).unwrap_or(false)
}

pub fn poll(window: &Window, monitor: &MonitorInfo) -> DesktopInput {
    let mut raw = NativeSample {
        suppress: 1,
        ..Default::default()
    };
    let _ = with_view(window, |view| unsafe { ve_mac_poll(view, &mut raw) });
    let xy = if raw.valid != 0 {
        normalized_pixel(
            raw.u,
            raw.v,
            monitor.left,
            monitor.top,
            monitor.width,
            monitor.height,
        )
    } else {
        None
    };
    DesktopInput {
        pointer: xy,
        left_down: raw.down != 0,
        suppress_click: raw.suppress != 0 || xy.is_none(),
    }
}

#[path = "macos_geometry.rs"]
mod geometry;
use geometry::normalized_pixel;
