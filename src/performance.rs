//! Per-output frame deadlines and conservative desktop occlusion. No render thread,
//! game-process access, window title collection, hooks, global timer changes or busy-wait.
use crate::contracts::{Config, DesktopEvent, MonitorInfo, PerfSnapshot, PerformanceMode};
use std::time::{Duration, Instant};

const PROBE: Duration = Duration::from_millis(500);
const QUIET: Duration = Duration::from_secs(1);
const MAX_TILES: usize = 96;
const MAX_FRAGMENTS: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
impl Rect {
    fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
    fn valid(self) -> bool {
        self.left < self.right && self.top < self.bottom
    }
    fn monitor(m: &MonitorInfo) -> Self {
        Self::new(
            m.left,
            m.top,
            m.left.saturating_add_unsigned(m.width),
            m.top.saturating_add_unsigned(m.height),
        )
    }
    fn intersect(self, b: Self) -> Self {
        Self::new(
            self.left.max(b.left),
            self.top.max(b.top),
            self.right.min(b.right),
            self.bottom.min(b.bottom),
        )
    }
    fn covers(self, b: Self) -> bool {
        b.valid() && self.intersect(b) == b
    }
}

/// Work only at the slow visibility probe. Subtract the union of opaque tiles;
/// a bounding box or sum of areas would incorrectly fill gaps and count overlaps twice.
/// Complexity and memory are bounded. Uncertain/excessively fragmented -> keep drawing.
fn union_covers(m: Rect, tiles: &[Rect], scratch: &mut (Vec<Rect>, Vec<Rect>)) -> bool {
    let (a, b) = scratch;
    a.clear();
    b.clear();
    if !m.valid() {
        return false;
    }
    a.push(m);
    for tile in tiles {
        if tile.covers(m) {
            return true;
        }
        if !tile.intersect(m).valid() {
            continue;
        }
        b.clear();
        for r in a.iter().copied() {
            let i = r.intersect(*tile);
            if i.valid() {
                let parts = [
                    Rect::new(r.left, r.top, r.right, i.top),
                    Rect::new(r.left, i.bottom, r.right, r.bottom),
                    Rect::new(r.left, i.top, i.left, i.bottom),
                    Rect::new(i.right, i.top, r.right, i.bottom),
                ];
                for p in parts {
                    if p.valid() {
                        if b.len() >= MAX_FRAGMENTS {
                            return false;
                        }
                        b.push(p);
                    }
                }
            } else {
                if b.len() >= MAX_FRAGMENTS {
                    return false;
                }
                b.push(r);
            }
        }
        if b.is_empty() {
            return true;
        }
        std::mem::swap(a, b);
    }
    false
}

#[derive(Clone, Copy, Debug, Default)]
struct Visibility {
    opaque: bool,
    foreground_fullscreen: bool,
}
struct Output {
    id: String,
    bounds: Rect,
    vis: Visibility,
    hz: u32,
    due: Option<Instant>,
    refresh: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct FramePlan {
    pub draw: bool,
    pub fps: u32,
    pub quality: f32,
}

fn mode(config: &Config, refresh: u32, idle: Duration) -> (u32, f32) {
    // Invalid/missing EDID is common for virtual screens. Do not unleash 144 FPS there.
    let ceiling = if refresh < 2 { 60 } else { refresh };
    let (target, quality) = match config.performance_mode {
        PerformanceMode::Eco => (
            if idle >= Duration::from_secs(3) {
                15
            } else {
                30
            },
            0.55_f32,
        ),
        PerformanceMode::Balanced => (60, 1.),
        PerformanceMode::High => (144, 1.),
        PerformanceMode::Adaptive => {
            if idle < Duration::from_secs(2) {
                (120, 1.)
            } else if idle < Duration::from_secs(8) {
                (60, 1.)
            } else if idle < Duration::from_secs(20) {
                (30, 0.82)
            } else {
                (15, 0.65)
            }
        }
    };
    let limit = if config.fps_limit == 0 {
        ceiling
    } else {
        config.fps_limit
    };
    let q = if config.quality.is_finite() {
        config.quality.clamp(0., 1.)
    } else {
        1.
    };
    (target.min(ceiling).min(limit).max(1), quality.min(q))
}

struct Stats {
    since: Instant,
    frames: u64,
    frame_seconds: f64,
    ticks: Option<u64>,
    logical: f64,
    current: PerfSnapshot,
}
impl Stats {
    fn new(now: Instant) -> Self {
        let (ticks, memory) = native::usage();
        Self {
            since: now,
            frames: 0,
            frame_seconds: 0.,
            ticks,
            logical: f64::from(native::logical_processors()),
            current: PerfSnapshot {
                memory_mb: memory.unwrap_or_default(),
                ..Default::default()
            },
        }
    }
    fn sample(&mut self, now: Instant) {
        let d = now.saturating_duration_since(self.since);
        if d < QUIET {
            return;
        }
        let elapsed = d.as_secs_f64();
        self.current.fps = (self.frames as f64 / elapsed) as f32;
        self.current.frame_ms = if self.frames > 0 {
            (1000. * self.frame_seconds / self.frames as f64) as f32
        } else {
            0.
        };
        let (ticks, memory) = native::usage();
        if let (Some(a), Some(b)) = (self.ticks, ticks) {
            self.current.cpu_percent = ((b.saturating_sub(a) as f64 * 1e-7 * 100.)
                / (elapsed * self.logical))
                .clamp(0., 100.) as f32;
        }
        if let Some(m) = memory {
            self.current.memory_mb = m;
        }
        self.ticks = ticks;
        self.since = now;
        self.frames = 0;
        self.frame_seconds = 0.;
    }
}

/// Single-threaded; call poll then frame_plan once per selected output each pump iteration.
pub struct PerformanceController {
    outputs: Vec<Output>,
    tiles: Vec<Rect>,
    scratch: (Vec<Rect>, Vec<Rect>),
    next_probe: Instant,
    stopped: bool,
    suspended: bool,
    locked: bool,
    display_on: bool,
    bypass: Option<bool>,
    stats: Stats,
}
impl PerformanceController {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            outputs: Vec::new(),
            tiles: Vec::with_capacity(MAX_TILES),
            scratch: (
                Vec::with_capacity(MAX_FRAGMENTS),
                Vec::with_capacity(MAX_FRAGMENTS),
            ),
            next_probe: now,
            stopped: false,
            suspended: false,
            locked: false,
            display_on: true,
            bypass: None,
            stats: Stats::new(now),
        }
    }
    pub fn sync_monitors(&mut self, monitors: &[MonitorInfo]) {
        self.outputs.clear();
        self.outputs.extend(monitors.iter().map(|m| Output {
            id: m.id.clone(),
            bounds: Rect::monitor(m),
            vis: Visibility::default(),
            hz: 0,
            due: None,
            refresh: false,
        }));
        self.invalidate();
    }
    fn invalidate(&mut self) {
        self.bypass = None;
        for out in &mut self.outputs {
            out.vis = Visibility::default();
            out.hz = 0;
            out.due = None;
        }
    }
    pub fn handle_event(&mut self, e: &DesktopEvent) {
        match *e {
            DesktopEvent::PowerSuspend => self.suspended = true,
            DesktopEvent::PowerResume => self.suspended = false,
            DesktopEvent::MonitorPower(on) => self.display_on = on,
            DesktopEvent::SessionLock(locked) => self.locked = locked,
            DesktopEvent::Quit => self.stopped = true,
            DesktopEvent::DisplayChanged | DesktopEvent::ShellRestarted => {}
        }
        self.invalidate();
    }
    fn hard_paused(&self) -> bool {
        self.stopped || self.suspended || self.locked || !self.display_on
    }
    pub fn poll(&mut self, now: Instant, preview: bool, user_paused: bool) {
        let bypass = preview || user_paused || self.hard_paused() || self.outputs.is_empty();
        if self.bypass == Some(bypass) && now < self.next_probe {
            return;
        }
        self.bypass = Some(bypass);
        self.next_probe = now + if bypass { QUIET } else { PROBE };
        self.tiles.clear();
        let fg = if bypass {
            None
        } else {
            native::windows(&mut self.tiles)
        };
        for o in &mut self.outputs {
            let vis = Visibility {
                foreground_fullscreen: fg.is_some_and(|r| r.covers(o.bounds)),
                opaque: !bypass && union_covers(o.bounds, &self.tiles, &mut self.scratch),
            };
            // Win+D can raise the desktop in front of windows that still report
            // WS_VISIBLE. Actual hit-test evidence of a visible desktop vetoes either inference.
            o.vis =
                if (vis.foreground_fullscreen || vis.opaque) && native::desktop_exposed(o.bounds) {
                    Visibility::default()
                } else {
                    vis
                };
        }
    }
    /// Recheck stale coverage now. One explicit edit may pass the opaque-window
    /// heuristic, but never overrides pause, power, lock or foreground gaming.
    pub fn request_refresh(&mut self) {
        self.bypass = None;
        for o in &mut self.outputs {
            o.refresh = true;
            o.due = None;
        }
    }
    pub fn gaming(&self, c: &Config) -> bool {
        c.gaming_mode && self.outputs.iter().any(|o| o.vis.foreground_fullscreen)
    }
    pub fn needs_input(&self, c: &Config) -> bool {
        !self.hard_paused()
            && self
                .outputs
                .iter()
                .any(|o| !o.vis.opaque && !(c.gaming_mode && o.vis.foreground_fullscreen))
    }
    pub fn retry_present(&mut self, m: &MonitorInfo, now: Instant) {
        if let Some(o) = self.outputs.iter_mut().find(|o| o.id == m.id) {
            o.due = Some(now + Duration::from_millis(8));
            o.refresh = true;
        }
    }
    pub fn frame_plan(
        &mut self,
        monitor: &MonitorInfo,
        now: Instant,
        config: &Config,
        idle: Duration,
        user_paused: bool,
    ) -> FramePlan {
        let global = user_paused || self.hard_paused();
        let Some(o) = self.outputs.iter_mut().find(|o| o.id == monitor.id) else {
            return FramePlan {
                draw: false,
                fps: 0,
                quality: 0.,
            };
        };
        if global
            || (o.vis.opaque && !o.refresh)
            || (config.gaming_mode && o.vis.foreground_fullscreen)
        {
            o.due = None;
            o.hz = 0;
            return FramePlan {
                draw: false,
                fps: 0,
                quality: 0.,
            };
        }
        let (fps, quality) = mode(config, monitor.refresh_hz, idle);
        let interval = Duration::from_secs_f64(1. / f64::from(fps));
        let due = if o.hz != fps {
            now
        } else {
            o.due.unwrap_or(now)
        };
        let draw = now >= due;
        if draw {
            o.refresh = false;
            // Preserve phase under fractional-millisecond wake jitter. If over a whole
            // interval late, skip missed frames rather than issuing catch-up submissions.
            o.due = Some(if now.saturating_duration_since(due) >= interval {
                now + interval
            } else {
                due + interval
            });
        }
        o.hz = fps;
        FramePlan { draw, fps, quality }
    }
    pub fn next_wait_ms(&self, now: Instant) -> u32 {
        let deadline = self
            .outputs
            .iter()
            .filter_map(|m| m.due)
            .fold(self.next_probe, Instant::min);
        // Positive ceil is intentional: never poll/spin on a submillisecond remainder.
        deadline
            .saturating_duration_since(now)
            .as_nanos()
            .div_ceil(1_000_000)
            .clamp(1, 1000) as u32
    }
    pub fn record_frame(&mut self, cpu_elapsed: Duration) {
        self.stats.frames = self.stats.frames.saturating_add(1);
        self.stats.frame_seconds += cpu_elapsed.as_secs_f64();
    }
    pub fn snapshot(&mut self, now: Instant) -> PerfSnapshot {
        self.stats.sample(now);
        let mut s = self.stats.current;
        s.active_monitors = self.outputs.iter().filter(|o| o.hz > 0).count() as u32;
        s.paused_monitors = self.outputs.len() as u32 - s.active_monitors;
        s
    }
}

#[cfg(windows)]
mod native {
    use super::{Rect, MAX_TILES};
    use windows::core::BOOL;
    use windows::Win32::{
        Foundation::{FILETIME, HWND, LPARAM, POINT, RECT},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::{ClientToScreen, GetWindowRgnBox, SIMPLEREGION},
        },
        System::{
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessTimes},
        },
        UI::WindowsAndMessaging::*,
    };

    pub(super) fn logical_processors() -> u32 {
        use windows::Win32::System::Threading::{GetActiveProcessorCount, ALL_PROCESSOR_GROUPS};
        unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS).max(1) }
    }
    pub(super) fn usage() -> (Option<u64>, Option<f32>) {
        unsafe {
            let proc = GetCurrentProcess();
            let (mut birth, mut exit, mut kernel, mut user) = (
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
            );
            let tick =
                |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
            let cpu = GetProcessTimes(proc, &mut birth, &mut exit, &mut kernel, &mut user)
                .ok()
                .map(|_| tick(kernel).saturating_add(tick(user)));
            let cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let mut mem = PROCESS_MEMORY_COUNTERS {
                cb,
                ..Default::default()
            };
            let rss = K32GetProcessMemoryInfo(proc, &mut mem, cb)
                .as_bool()
                .then_some(mem.WorkingSetSize as f32 / (1024. * 1024.));
            (cpu, rss)
        }
    }

    struct Collector<'a> {
        tiles: &'a mut Vec<Rect>,
        shell: HWND,
        fg: HWND,
        pid: u32,
        fullscreen: Option<Rect>,
    }
    fn class_is(name: &[u16], s: &[u8]) -> bool {
        name.len() == s.len() && name.iter().zip(s).all(|(&c, &b)| c == u16::from(b))
    }
    unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> BOOL {
        // EnumWindows calls synchronously on this thread. Never retain HWNDs or this pointer.
        let c = &mut *(param.0 as *mut Collector<'_>);
        if hwnd == c.shell || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return true.into();
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0 || pid == c.pid {
            return true.into();
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if ex & (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0) != 0 {
            return true.into();
        }
        let mut name = [0u16; 96];
        let n = GetClassNameW(hwnd, &mut name);
        if n <= 0
            || [
                b"Progman".as_slice(),
                b"WorkerW",
                b"SHELLDLL_DefView",
                b"Shell_TrayWnd",
                b"Shell_SecondaryTrayWnd",
            ]
            .iter()
            .any(|s| class_is(&name[..n as usize], s))
        {
            return true.into();
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4).is_err()
            || cloaked != 0
        {
            return true.into();
        }
        // A non-rectangular region may contain holes. A simple region is rectangular
        // and expressed relative to the window origin; intersect it with both bounds.
        let mut region = RECT::default();
        let kind = GetWindowRgnBox(hwnd, &mut region);
        let clip = if kind == SIMPLEREGION {
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r).is_err() {
                return true.into();
            }
            Some(Rect::new(
                r.left.saturating_add(region.left),
                r.top.saturating_add(region.top),
                r.left.saturating_add(region.right),
                r.top.saturating_add(region.bottom),
            ))
        } else if kind.0 == 0 {
            None
        } else {
            return true.into();
        };
        let clipped = |r: Rect| clip.map_or(r, |c| c.intersect(r));
        if hwnd == c.fg {
            let mut r = RECT::default();
            let mut pos = POINT::default();
            if GetClientRect(hwnd, &mut r).is_ok() && ClientToScreen(hwnd, &mut pos).as_bool() {
                c.fullscreen = Some(clipped(Rect::new(
                    pos.x,
                    pos.y,
                    pos.x.saturating_add(r.right),
                    pos.y.saturating_add(r.bottom),
                )));
            }
        }
        if c.tiles.len() < MAX_TILES && ex & WS_EX_NOREDIRECTIONBITMAP.0 == 0 {
            let mut r = RECT::default();
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut r as *mut RECT).cast(),
                std::mem::size_of::<RECT>() as u32,
            )
            .is_ok()
            {
                let r = clipped(Rect::new(r.left, r.top, r.right, r.bottom));
                if r.valid() {
                    c.tiles.push(r)
                }
            }
        }
        true.into()
    }
    pub(super) fn desktop_exposed(m: Rect) -> bool {
        unsafe {
            // Five sample points only, and only after our geometry found full coverage.
            // Do not access pixels, window text, file paths or other processes.
            let lerp = |lo: i32, hi: i32, n: i64| {
                (i64::from(lo) + (i64::from(hi) - i64::from(lo) - 1) * n / 4) as i32
            };
            for (u, v) in [(2, 2), (1, 1), (3, 1), (1, 3), (3, 3)] {
                let at = WindowFromPoint(POINT {
                    x: lerp(m.left, m.right, u),
                    y: lerp(m.top, m.bottom, v),
                });
                if at.0.is_null() {
                    return true;
                }
                let root = GetAncestor(at, GA_ROOT);
                let mut name = [0u16; 96];
                let n = GetClassNameW(root, &mut name);
                if n <= 0 {
                    return true;
                }
                if [b"Progman".as_slice(), b"WorkerW", b"SHELLDLL_DefView"]
                    .iter()
                    .any(|s| class_is(&name[..n as usize], s))
                {
                    return true;
                }
            }
            false
        }
    }
    pub(super) fn windows(tiles: &mut Vec<Rect>) -> Option<Rect> {
        unsafe {
            let mut c = Collector {
                tiles,
                shell: GetShellWindow(),
                fg: GetForegroundWindow(),
                pid: GetCurrentProcessId(),
                fullscreen: None,
            };
            if EnumWindows(Some(visit), LPARAM((&mut c as *mut Collector<'_>) as isize)).is_err() {
                c.tiles.clear();
                return None;
            }
            c.fullscreen
        }
    }
}
#[cfg(not(windows))]
mod native {
    use super::Rect;
    pub(super) fn logical_processors() -> u32 {
        std::thread::available_parallelism().map_or(1, |n| n.get()) as u32
    }
    pub(super) fn usage() -> (Option<u64>, Option<f32>) {
        (None, None)
    }
    pub(super) fn windows(_: &mut Vec<Rect>) -> Option<Rect> {
        None
    }
    pub(super) fn desktop_exposed(_: Rect) -> bool {
        false
    }
}

#[cfg(test)]
#[path = "performance/tests.rs"]
mod tests;
