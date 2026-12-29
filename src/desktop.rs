//! Desktop windows never become top-level unless the user explicitly selects preview.
use crate::contracts::{DesktopEvent, MonitorInfo};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    mem::size_of,
};
use windows::{
    core::{w, BOOL, GUID, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Power::*, RemoteDesktop::*, Threading::*},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};
type R<T> = Result<T, String>;
const DISPLAY_GUID: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
const HOST: PCWSTR = w!("VoidEye.EventSink.1");
const VIEW: PCWSTR = w!("VoidEye.DesktopSurface.1");
const PREVIEW: PCWSTR = w!("VoidEye.PreviewSurface.1");
thread_local! {static EVENTS:RefCell<Vec<DesktopEvent>>=const{RefCell::new(Vec::new())};static TASKBAR:Cell<u32>=const{Cell::new(0)};}
fn event(e: DesktopEvent) {
    EVENTS.with(|q| q.borrow_mut().push(e));
}
fn err(e: windows::core::Error) -> String {
    e.to_string()
}
fn wh(v: isize) -> HWND {
    HWND(v as *mut c_void)
}
pub fn init_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}
unsafe extern "system" fn monitor_cb(m: HMONITOR, _: HDC, _: *mut RECT, ctx: LPARAM) -> BOOL {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(m, &mut info.monitorInfo).as_bool() {
        let r = info.monitorInfo.rcMonitor;
        let len = info
            .szDevice
            .iter()
            .position(|&x| x == 0)
            .unwrap_or(info.szDevice.len());
        let mut mode = DEVMODEW::default();
        mode.dmSize = size_of::<DEVMODEW>() as u16;
        let hz = if EnumDisplaySettingsW(
            PCWSTR(info.szDevice.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut mode,
        )
        .as_bool()
            && mode.dmDisplayFrequency > 1
        {
            mode.dmDisplayFrequency
        } else {
            60
        };
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        if r.right > r.left && r.bottom > r.top {
            (*(ctx.0 as *mut Vec<MonitorInfo>)).push(MonitorInfo {
                id: String::from_utf16_lossy(&info.szDevice[..len]),
                left: r.left,
                top: r.top,
                width: (r.right - r.left) as u32,
                height: (r.bottom - r.top) as u32,
                refresh_hz: hz,
                dpi: dx,
                primary: info.monitorInfo.dwFlags & 1 != 0,
            });
        }
    }
    BOOL(1)
}
pub fn enumerate_monitors() -> R<Vec<MonitorInfo>> {
    let mut v: Vec<MonitorInfo> = Vec::new();
    unsafe {
        if !EnumDisplayMonitors(
            None,
            None,
            Some(monitor_cb),
            LPARAM((&mut v as *mut Vec<MonitorInfo>) as isize),
        )
        .as_bool()
            || v.is_empty()
        {
            return Err("No active Windows monitors".into());
        }
    }
    v.sort_by_key(|m| (!m.primary, m.left, m.top));
    Ok(v)
}
unsafe extern "system" fn host_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if TASKBAR.with(|m| m.get() != 0 && msg == m.get()) {
        event(DesktopEvent::ShellRestarted);
        return LRESULT(0);
    }
    match msg {
        WM_ENDSESSION if wp.0 != 0 => event(DesktopEvent::Quit),
        WM_DISPLAYCHANGE => event(DesktopEvent::DisplayChanged),
        WM_WTSSESSION_CHANGE => match wp.0 as u32 {
            WTS_SESSION_LOCK => event(DesktopEvent::SessionLock(true)),
            WTS_SESSION_UNLOCK => event(DesktopEvent::SessionLock(false)),
            _ => {}
        },
        WM_POWERBROADCAST => {
            match wp.0 as u32 {
                PBT_APMSUSPEND => event(DesktopEvent::PowerSuspend),
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL => {
                    event(DesktopEvent::PowerResume)
                }
                PBT_POWERSETTINGCHANGE if lp.0 != 0 => {
                    let p = lp.0 as *const POWERBROADCAST_SETTING;
                    if std::ptr::addr_of!((*p).PowerSetting).read_unaligned() == DISPLAY_GUID
                        && std::ptr::addr_of!((*p).DataLength).read_unaligned() == 4
                    {
                        let state = std::ptr::addr_of!((*p).Data).cast::<u32>().read_unaligned();
                        event(DesktopEvent::MonitorPower(state != 0));
                    }
                }
                _ => {}
            }
            return LRESULT(1);
        }
        WM_CLOSE => {
            event(DesktopEvent::Quit);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}
unsafe extern "system" fn view_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(h, m, w, l),
    }
}
unsafe extern "system" fn preview_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_CLOSE => {
            event(DesktopEvent::Quit);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(h, m, w, l),
    }
}
unsafe fn module() -> R<HINSTANCE> {
    Ok(HINSTANCE(GetModuleHandleW(None).map_err(err)?.0))
}
unsafe fn register(name: PCWSTR, proc: WNDPROC) -> R<()> {
    let wc = WNDCLASSW {
        lpfnWndProc: proc,
        hInstance: module()?,
        lpszClassName: name,
        ..Default::default()
    };
    if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
        return Err(err(windows::core::Error::from_win32()));
    }
    Ok(())
}
unsafe fn pid(h: HWND) -> u32 {
    let mut p = 0;
    GetWindowThreadProcessId(h, Some(&mut p));
    p
}
unsafe fn class_eq(h: HWND, name: &str) -> bool {
    let mut b = [0u16; 96];
    let n = GetClassNameW(h, &mut b).max(0) as usize;
    b[..n].iter().copied().eq(name.encode_utf16())
}
unsafe fn absent_defview(h: HWND) -> bool {
    FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).is_err()
}
#[derive(Copy, Clone)]
struct Shell {
    worker: HWND,
    icons: HWND,
    proc_id: u32,
    parent: HWND,
    raised: bool,
}
/// Discover only a sibling *below* DefView or its owning top-level host, in Explorer's process.
unsafe fn fits(host: HWND, m: &MonitorInfo) -> bool {
    let mut pt = POINT {
        x: m.left,
        y: m.top,
    };
    let mut r = RECT::default();
    ScreenToClient(host, &mut pt).as_bool()
        && GetClientRect(host, &mut r).is_ok()
        && pt.x >= r.left
        && pt.y >= r.top
        && pt.x.saturating_add(m.width as i32) <= r.right
        && pt.y.saturating_add(m.height as i32) <= r.bottom
}
unsafe fn below(
    after: HWND,
    parent: Option<HWND>,
    proc_id: u32,
    m: Option<&MonitorInfo>,
) -> Option<HWND> {
    let mut s = GetWindow(after, GW_HWNDNEXT).ok();
    for _ in 0..2048 {
        let h = s?;
        if class_eq(h, "WorkerW")
            && pid(h) == proc_id
            && absent_defview(h)
            && IsWindowVisible(h).as_bool()
            && parent.is_none_or(|p| GetParent(h).ok() == Some(p))
            && m.is_none_or(|m| fits(parent.unwrap_or(h), m))
        {
            return Some(h);
        }
        s = GetWindow(h, GW_HWNDNEXT).ok();
    }
    None
}
unsafe fn discover(prog: HWND, proc_id: u32, m: Option<&MonitorInfo>) -> Option<Shell> {
    // Windows 11 may put the wallpaper WorkerW and icon view under Progman.
    if let Ok(icons) = FindWindowExW(Some(prog), None, w!("SHELLDLL_DefView"), None) {
        if pid(icons) == proc_id {
            if let Some(worker) = below(icons, Some(prog), proc_id, m) {
                return Some(Shell {
                    worker,
                    icons,
                    proc_id,
                    parent: prog,
                    raised: true,
                });
            }
        }
    }
    let mut h = GetTopWindow(None).ok();
    for _ in 0..4096 {
        let cur = h?;
        if pid(cur) == proc_id && (cur == prog || class_eq(cur, "WorkerW")) {
            if let Ok(icons) = FindWindowExW(Some(cur), None, w!("SHELLDLL_DefView"), None) {
                if pid(icons) == proc_id {
                    if let Some(worker) = below(cur, None, proc_id, m) {
                        return Some(Shell {
                            worker,
                            icons,
                            proc_id,
                            parent: worker,
                            raised: false,
                        });
                    }
                }
            }
        }
        h = GetWindow(cur, GW_HWNDNEXT).ok();
    }
    None
}
unsafe fn shell() -> R<Shell> {
    let prog =
        FindWindowW(w!("Progman"), None).map_err(|_| "Explorer Progman unavailable".to_string())?;
    let p = pid(GetShellWindow());
    if p == 0 || pid(prog) != p {
        return Err("Unverified Explorer shell".into());
    }
    if let Some(s) = discover(prog, p, None) {
        return Ok(s);
    }
    // Ask Explorer to create its own wallpaper layer; never modify, move or hide Explorer's existing windows.
    let _ = SendMessageTimeoutW(
        prog,
        0x052c,
        WPARAM(0xD),
        LPARAM(1),
        SMTO_ABORTIFHUNG | SMTO_BLOCK,
        500,
        None,
    );
    if let Some(s) = discover(prog, p, None) {
        return Ok(s);
    }
    let _ = SendMessageTimeoutW(
        prog,
        0x052c,
        WPARAM(0),
        LPARAM(0),
        SMTO_ABORTIFHUNG | SMTO_BLOCK,
        500,
        None,
    );
    discover(prog, p, None).ok_or_else(|| {
        "Explorer has no verified visible WorkerW below desktop icons; no overlay was created"
            .into()
    })
}
/// A low-frequency check of sibling order; an unknown arrangement is never shown.
unsafe fn is_below(after: HWND, target: HWND) -> bool {
    let mut h = after;
    for _ in 0..2048 {
        let Ok(next) = GetWindow(h, GW_HWNDNEXT) else {
            return false;
        };
        if next == target {
            return true;
        }
        h = next;
    }
    false
}
impl Shell {
    unsafe fn valid(self, h: HWND) -> bool {
        IsWindow(Some(self.worker)).as_bool()
            && IsWindow(Some(self.icons)).as_bool()
            && pid(self.worker) == self.proc_id
            && class_eq(self.worker, "WorkerW")
            && absent_defview(self.worker)
            && GetParent(h).ok() == Some(self.parent)
            && if self.raised {
                is_below(self.icons, h) && is_below(h, self.worker)
            } else {
                GetParent(self.icons)
                    .ok()
                    .is_some_and(|p| is_below(p, self.worker))
            }
    }
    unsafe fn hidden_child(self, m: &MonitorInfo, probe: bool) -> R<Surface> {
        let mut pt = POINT {
            x: m.left,
            y: m.top,
        };
        if !ScreenToClient(self.parent, &mut pt).as_bool() {
            return Err("WorkerW coordinate mapping failed".into());
        }
        let mut style = WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT;
        if self.raised {
            style |= WS_EX_LAYERED
        }
        let h = CreateWindowExW(
            style,
            VIEW,
            w!("VoidEye"),
            WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            pt.x,
            pt.y,
            m.width as i32,
            m.height as i32,
            Some(self.parent),
            None,
            Some(module()?),
            None,
        )
        .map_err(err)?;
        let surface = Surface {
            monitor: m.clone(),
            hwnd: h.0 as isize,
            shell: Some(self),
        };
        if self.raised {
            // 24H2: the opaque layered child is a sibling BETWEEN transparent DefView and WorkerW.
            SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA).map_err(err)?;
            SetWindowPos(
                h,
                Some(self.icons),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
            .map_err(err)?;
        }
        if !self.valid(h) || probe && IsWindowVisible(h).as_bool() {
            return Err("Invalid behind-icons layout; window removed".into());
        }
        Ok(surface)
    }
}
pub struct Surface {
    pub monitor: MonitorInfo,
    pub hwnd: isize,
    shell: Option<Shell>,
}
impl Surface {
    /// Notify the compositor and the validated desktop host on a new eye,
    /// after a real Present or once to wake an occluded surface. Never move, raise, activate or restart Explorer.
    pub(crate) fn repaint_after_present(&self) {
        unsafe {
            let h = wh(self.hwnd);
            let Some(shell) = self.shell else {
                return;
            }; // preview uses normal DXGI composition
            if pid(h) != GetCurrentProcessId()
                || !class_eq(h, "VoidEye.DesktopSurface.1")
                || !shell.valid(h)
                || pid(shell.parent) != shell.proc_id
            {
                return;
            }
            // Asynchronous invalidation only: do not call UPDATENOW/ERASENOW
            // on Explorer's thread. No erase, no focus or Z-order changes.
            let _ = RedrawWindow(
                Some(h),
                None,
                None,
                RDW_INVALIDATE | RDW_NOERASE | RDW_NOCHILDREN,
            );
            let _ = RedrawWindow(
                Some(shell.parent),
                None,
                None,
                RDW_INVALIDATE | RDW_NOERASE | RDW_ALLCHILDREN,
            );
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            // Destroy only still-owned HWNDs; Explorer can destroy/recycle its children asynchronously.
            let h = wh(self.hwnd);
            if pid(h) == GetCurrentProcessId()
                && (class_eq(h, "VoidEye.DesktopSurface.1")
                    || class_eq(h, "VoidEye.PreviewSurface.1"))
            {
                let _ = DestroyWindow(h);
            }
        }
    }
}
pub struct Desktop {
    surfaces: Vec<Surface>,
    sink: HWND,
    power: Option<HPOWERNOTIFY>,
    wts: bool,
    timer: Option<HANDLE>,
}
impl Desktop {
    pub fn new() -> R<Self> {
        unsafe {
            register(HOST, Some(host_proc))?;
            register(VIEW, Some(view_proc))?;
            register(PREVIEW, Some(preview_proc))?;
            TASKBAR.with(|m| m.set(RegisterWindowMessageW(w!("TaskbarCreated"))));
            let sink = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                HOST,
                w!("VoidEye events"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module()?),
                None,
            )
            .map_err(err)?;
            let power = RegisterPowerSettingNotification(
                HANDLE(sink.0),
                &DISPLAY_GUID,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
            .ok();
            let wts = WTSRegisterSessionNotification(sink, NOTIFY_FOR_THIS_SESSION).is_ok();
            let timer = CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
            .ok();
            Ok(Self {
                surfaces: Vec::new(),
                sink,
                power,
                wts,
                timer,
            })
        }
    }
    /// App releases all previous swap chains before calling. On error newly created windows roll back.
    pub fn sync(&mut self, monitors: &[MonitorInfo], preview: bool) -> R<()> {
        unsafe {
            self.surfaces.clear();
            if monitors.is_empty() {
                return Ok(());
            }
            let layer = if preview { None } else { Some(shell()?) };
            let mut replacement = Vec::new();
            for m in monitors {
                let mut monitor = m.clone();
                if let Some(s) = layer {
                    let chosen = if fits(s.parent, m) {
                        s
                    } else {
                        let prog = FindWindowW(w!("Progman"), None).map_err(err)?;
                        discover(prog, s.proc_id, Some(m))
                            .ok_or_else(|| format!("Explorer layer does not span {}", m.id))?
                    };
                    replacement.push(chosen.hidden_child(m, false)?);
                    continue;
                }
                let h = {
                    let sx = (m.width as f64 * 0.68).min(960.) / m.width as f64;
                    let sy = (m.height as f64 * 0.68).min(540.) / m.height as f64;
                    let scale = sx.min(sy);
                    let (w, h) = (
                        (m.width as f64 * scale).round() as i32,
                        (m.height as f64 * scale).round() as i32,
                    );
                    let wnd = CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        PREVIEW,
                        w!("VoidEye • Preview"),
                        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                        m.left + (m.width as i32 - w) / 2,
                        m.top + (m.height as i32 - h) / 2,
                        w,
                        h,
                        None,
                        None,
                        Some(module()?),
                        None,
                    )
                    .map_err(err)?;
                    let mut r = RECT::default();
                    let mut origin = POINT::default();
                    if GetClientRect(wnd, &mut r).is_err()
                        || !ClientToScreen(wnd, &mut origin).as_bool()
                    {
                        let _ = DestroyWindow(wnd);
                        return Err("Preview client geometry unavailable".into());
                    }
                    monitor.width = (r.right - r.left).max(1) as u32;
                    monitor.height = (r.bottom - r.top).max(1) as u32;
                    monitor.left = origin.x;
                    monitor.top = origin.y;
                    wnd
                };
                replacement.push(Surface {
                    monitor,
                    hwnd: h.0 as isize,
                    shell: None,
                });
            }
            // Only show after the whole new layout is valid; never activate or go topmost.
            for s in &replacement {
                let h = wh(s.hwnd);
                if let Some(shell) = s.shell {
                    let flags = SWP_NOMOVE
                        | SWP_NOSIZE
                        | SWP_NOACTIVATE
                        | SWP_NOOWNERZORDER
                        | SWP_SHOWWINDOW;
                    if shell.raised {
                        SetWindowPos(h, Some(shell.icons), 0, 0, 0, 0, flags).map_err(err)?
                    } else {
                        SetWindowPos(h, None, 0, 0, 0, 0, flags | SWP_NOZORDER).map_err(err)?
                    }
                    if !shell.valid(h) {
                        return Err("Explorer layout changed while attaching".into());
                    }
                } else {
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                }
            }
            self.surfaces = replacement;
            Ok(())
        }
    }
    /// Test path: never requests shell changes and never shows the sacrificial window.
    /// A missing WorkerW is a normal result before any wallpaper application starts.
    pub fn hidden_existing_worker_probe(&self, m: &MonitorInfo) -> R<Option<Surface>> {
        unsafe {
            let Ok(prog) = FindWindowW(w!("Progman"), None) else {
                return Ok(None);
            };
            let p = pid(GetShellWindow());
            if p == 0 || pid(prog) != p {
                return Ok(None);
            }
            let Some(layer) = discover(prog, p, None) else {
                return Ok(None);
            };
            let mut monitor = m.clone();
            monitor.width = 64;
            monitor.height = 64;
            let s = layer.hidden_child(&monitor, true)?;
            Ok(Some(s))
        }
    }
    pub fn surfaces(&self) -> &[Surface] {
        &self.surfaces
    }
    pub fn healthy(&self) -> bool {
        unsafe {
            self.surfaces.iter().all(|s| {
                let h = wh(s.hwnd);
                IsWindow(Some(h)).as_bool() && s.shell.is_none_or(|l| l.valid(h))
            })
        }
    }
    pub fn pump(&self) -> Vec<DesktopEvent> {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    event(DesktopEvent::Quit);
                    break;
                }
                if (WM_KEYFIRST..=WM_KEYLAST).contains(&msg.message)
                    && crate::ui::pretranslate(&msg)
                {
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()))
    }
    pub fn wait(&self, timeout_ms: u32) {
        unsafe {
            if (1..=35).contains(&timeout_ms) {
                if let Some(t) = self.timer {
                    let due = -(timeout_ms as i64 * 10000);
                    if SetWaitableTimer(t, &due, 0, None, None, false).is_ok() {
                        MsgWaitForMultipleObjectsEx(
                            Some(&[t]),
                            u32::MAX,
                            QS_ALLINPUT,
                            MWMO_INPUTAVAILABLE,
                        );
                        return;
                    }
                }
            }
            MsgWaitForMultipleObjectsEx(None, timeout_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            self.surfaces.clear();
            if let Some(t) = self.timer.take() {
                let _ = CloseHandle(t);
            }
            if let Some(p) = self.power.take() {
                let _ = UnregisterPowerSettingNotification(p);
            }
            if self.wts {
                let _ = WTSUnRegisterSessionNotification(self.sink);
            }
            let _ = DestroyWindow(self.sink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_sink_translates_synthetic_messages_without_changing_system_state() {
        let d = Desktop::new().expect("hidden notification sink");
        let _ = d.pump();
        unsafe {
            SendMessageW(d.sink, WM_DISPLAYCHANGE, None, None);
            SendMessageW(
                d.sink,
                WM_POWERBROADCAST,
                Some(WPARAM(PBT_APMSUSPEND as usize)),
                None,
            );
            SendMessageW(
                d.sink,
                WM_POWERBROADCAST,
                Some(WPARAM(PBT_APMRESUMEAUTOMATIC as usize)),
                None,
            );
            SendMessageW(
                d.sink,
                WM_WTSSESSION_CHANGE,
                Some(WPARAM(WTS_SESSION_LOCK as usize)),
                None,
            );
            SendMessageW(
                d.sink,
                WM_WTSSESSION_CHANGE,
                Some(WPARAM(WTS_SESSION_UNLOCK as usize)),
                None,
            );
        }
        let e = d.pump();
        assert!(e.iter().any(|e| matches!(e, DesktopEvent::DisplayChanged)));
        assert!(e.iter().any(|e| matches!(e, DesktopEvent::PowerSuspend)));
        assert!(e.iter().any(|e| matches!(e, DesktopEvent::PowerResume)));
        assert!(e
            .iter()
            .any(|e| matches!(e, DesktopEvent::SessionLock(true))));
        assert!(e
            .iter()
            .any(|e| matches!(e, DesktopEvent::SessionLock(false))));
        assert!(d.surfaces.is_empty());
    }
}
