//! Closes to tray; all persistence and renderer changes belong to the runtime.
//! All HWNDs and their fonts/brushes live and are destroyed on the owner thread.
use crate::contracts::i18n::{self, lfmt, tr, TextId};
use crate::contracts::{
    Language,
    Config, Design, EyePackInfo, MaterialMode, MonitorInfo, PerfSnapshot, PerformanceMode, Preset,
    PreviewPose, UiCommand,
};
use windows::core::{w, PCWSTR};
use windows::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE},
        Gdi::*,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::*,
        HiDpi::{GetDpiForSystem, GetDpiForWindow},
        WindowsAndMessaging::*,
    },
};
#[path = "ui/preview.rs"]
mod preview;
#[path = "ui/studio.rs"]
mod studio;
use studio::*;
#[path = "ui/tray.rs"]
mod tray;
#[path = "ui/win.rs"]
mod win;
#[allow(unused_imports)]
pub use win::pretranslate;
use win::*;
const PACK: i32 = 216;
const RELOAD_PACK: i32 = 217;
const LANGUAGE: i32 = 213;
const OPEN_PACK: i32 = 218;
const APPLY: i32 = 110;
const CANCEL: i32 = 111;
const PREVIEW: i32 = 215;
const HEX: i32 = 201;
const CARD: i32 = 1200;
const CATALOG: usize = 0;
const PROFILES: usize = 2;
const SYSTEM: usize = 3;
const MONITOR: usize = 4;
const MODE: i32 = 203;
const FPS: i32 = 204;
const MON: i32 = 205;
const NAME: i32 = 206;
const LOAD: i32 = 207;
const SAVE: i32 = 208;
const RESET: i32 = 209;
const ALL: i32 = 210;
const PAUSE: i32 = 211;
const MOTION: i32 = 400;
const FEATURE: i32 = 500;
const VALUE: i32 = 1000;
const METRIC: i32 = 2000;
const SLIDERS: [(TextId, f32, f32); 31] = [
    (TextId::EyeSize, 0.12, 1.60),
    (TextId::PositionX, 0., 1.),
    (TextId::PositionY, 0., 1.),
    (TextId::Pupil, 0.05, 0.95),
    (TextId::TrackingSpeed, 0.1, 3.),
    (TextId::Inertia, 0., 1.),
    (TextId::BlinkRate, 0.15, 3.),
    (TextId::Glow, 0., 1.),
    (TextId::Noise, 0., 1.),
    (TextId::Density, 0., 1.),
    (TextId::GlitchStrength, 0., 1.),
    (TextId::RenderQuality, 0.25, 1.),
    (TextId::Sensitivity, 0.2, 2.),
    (TextId::PupilContraction, 0., 1.),
    (TextId::Shake, 0., 1.),
    (TextId::ClickGlitch, 0., 1.),
    (TextId::ClickRecovery, 0.3, 3.),
    (TextId::GridSpacing, 2., 64.),
    (TextId::Density, 0., 1.),
    (TextId::StrokeWidth, 0.05, 0.95),
    (TextId::Angle, -180., 180.),
    (TextId::Contrast, 0., 2.),
    (TextId::Blend, 0., 1.),
    (TextId::TintMix, 0., 1.),
    (TextId::PatternAnimation, 0., 1.),
    (TextId::Depth, 0., 1.),
    (TextId::TiltHorizontal, 0., 55.),
    (TextId::TiltVertical, 0., 45.),
    (TextId::PulseStrength, 0., 1.),
    (TextId::PulseRate, 0.25, 3.),
    (TextId::SleepDelay, 10., 3600.),
];
const CHECKS: [TextId; 12] = [
    TextId::FollowCursor,
    TextId::SleepWhenIdle,
    TextId::Blinking,
    TextId::Deformation,
    TextId::MicroMovements,
    TextId::Glitch,
    TextId::PauseBehindGames,
    TextId::Autostart,
    TextId::ReactLeftClick,
    TextId::PatternFollowsEye,
    TextId::IdleAnimation,
    TextId::IdleAggression,
];
fn rail(w: i32) -> i32 {
    if w < 720 {
        152
    } else {
        180
    }
}
fn slider(c: &mut Config, i: usize) -> &mut f32 {
    match i {
        0 => &mut c.size,
        1 => &mut c.position[0],
        2 => &mut c.position[1],
        3 => &mut c.pupil_size,
        4 => &mut c.tracking_speed,
        5 => &mut c.inertia,
        6 => &mut c.blink_frequency,
        7 => &mut c.glow,
        8 => &mut c.noise,
        9 => &mut c.density,
        10 => &mut c.glitch,
        11 => &mut c.quality,
        12 => &mut c.click_sensitivity,
        13 => &mut c.click_contraction,
        14 => &mut c.click_shake,
        15 => &mut c.click_glitch,
        16 => &mut c.click_recovery,
        17 => &mut c.material.scale,
        18 => &mut c.material.density,
        19 => &mut c.material.stroke,
        20 => &mut c.material.angle,
        21 => &mut c.material.contrast,
        22 => &mut c.material.mix,
        23 => &mut c.material.tint_mix,
        24 => &mut c.material.animation,
        25 => &mut c.depth_strength,
        26 => &mut c.depth_yaw,
        27 => &mut c.depth_pitch,
        28 => &mut c.idle_intensity,
        29 => &mut c.idle_rate,
        30 => &mut c.sleep_delay_s,
        _ => unreachable!(),
    }
}
fn toggle(c: &mut Config, i: usize) -> &mut bool {
    match i {
        0 => &mut c.cursor_reaction,
        1 => &mut c.sleep_enabled,
        2 => &mut c.enable_blink,
        3 => &mut c.enable_deformation,
        4 => &mut c.enable_micro,
        5 => &mut c.enable_glitch,
        6 => &mut c.gaming_mode,
        7 => &mut c.autostart,
        8 => &mut c.react_clicks,
        9 => &mut c.material.surface_locked,
        10 => &mut c.idle_life,
        11 => &mut c.spontaneous_anger,
        _ => unreachable!(),
    }
}
const MODES: [PerformanceMode; 4] = [
    PerformanceMode::Eco,
    PerformanceMode::Balanced,
    PerformanceMode::High,
    PerformanceMode::Adaptive,
];
fn hex(rgb: [f32; 3]) -> String {
    let [r, g, b] = rgb.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}
fn read_hex(s: &str) -> Option<[f32; 3]> {
    let s = s.trim();
    let s = s.strip_prefix('#').unwrap_or(s);
    if s.len() != 6 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([16, 8, 0].map(|n| ((v >> n) & 255) as f32 / 255.))
}
unsafe fn get_text(h: HWND) -> String {
    let mut b = vec![0u16; (GetWindowTextLengthW(h).clamp(0, 8192) + 1) as usize];
    let n = GetWindowTextW(h, &mut b).max(0) as usize;
    String::from_utf16_lossy(&b[..n])
}
unsafe fn put(h: HWND, s: &str) {
    let v = wide(s);
    let _ = SetWindowTextW(h, PCWSTR(v.as_ptr()));
}
unsafe fn send(h: HWND, m: u32, w: usize, l: isize) -> isize {
    SendMessageW(h, m, Some(WPARAM(w)), Some(LPARAM(l))).0
}
unsafe fn redraw(h: HWND) {
    let _ = InvalidateRect(Some(h), None, false);
}
unsafe fn create(
    p: HWND,
    class: PCWSTR,
    s: &str,
    style: WINDOW_STYLE,
    ex: WINDOW_EX_STYLE,
    id: i32,
) -> Result<HWND, String> {
    let v = wide(s);
    CreateWindowExW(
        ex,
        class,
        PCWSTR(v.as_ptr()),
        WS_CHILD | WS_VISIBLE | style,
        0,
        0,
        1,
        1,
        Some(p),
        Some(HMENU(id as usize as _)),
        None,
        None,
    )
    .map_err(|e| lfmt!("Could not create control {id}: {e}", "Не удалось создать элемент {id}: {e}"))
}
struct Child {
    h: HWND,
    id: i32,
    left: i32,
    right: i32,
    y: i32,
    height: i32,
    pinned: bool,
}
struct Form {
    controls: Vec<Child>,
    extent: i32,
    scroll: i32,
}
impl Form {
    fn new() -> Self {
        Self {
            controls: vec![],
            extent: 0,
            scroll: 0,
        }
    }
}
pub struct Ui {
    state: Box<State>,
    hwnd: HWND,
    pinned: HWND,
    body: HWND,
    nav: Vec<HWND>,
    apply: HWND,
    cancel: HWND,
    classes: win::Classes,
    tray_enabled: bool,
    form: Form,
    draft: Config,
    saved: Config,
    monitors: Vec<MonitorInfo>,
    packs: Vec<EyePackInfo>,
    presets: Vec<String>,
    stats: PerfSnapshot,
    hex_input: String,
    fps_input: String,
    name_input: String,
    selection: i32,
    reset_armed: bool,
    studio: Studio,
    commands: Vec<UiCommand>,
}
impl Ui {
    pub fn new(c: &Config, m: &[MonitorInfo]) -> Result<Self, String> {
        Self::new_inner(c, m, true)
    }
    fn new_inner(c: &Config, m: &[MonitorInfo], tray_enabled: bool) -> Result<Self, String> {
        i18n::set(c.language);
        unsafe {
            let ins = HINSTANCE(GetModuleHandleW(None).map_err(|e| e.to_string())?.0);
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
            });
            let state = Box::new(State::new());
            let ptr = (&*state) as *const State as *const _;
            let cursor = LoadCursorW(None, IDC_ARROW).map_err(|e| e.to_string())?;
            // Stable taskbar grouping across portable builds (no registry/shortcut edit).
            // Hidden verification windows must not change the process's application identity.
            if tray_enabled {
                let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(w!(
                    "VoidEye.Wallpaper"
                ));
            }
            let classes = win::Classes::register(ins, cursor)?;
            let d = GetDpiForSystem().max(96);
            let mut work = RECT::default();
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut work as *mut RECT).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
            let ww = pos(920, d).min((work.right - work.left).max(pos(660, d)));
            let wh = pos(680, d).min((work.bottom - work.top).max(pos(480, d)));
            let hwnd = CreateWindowExW(
                WS_EX_APPWINDOW,
                MAIN,
                PCWSTR(wide(tr(TextId::WindowTitle)).as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                ww,
                wh,
                None,
                None,
                Some(ins),
                Some(ptr),
            )
            .map_err(|e| e.to_string())?;
            state.main.set(hwnd);
            state.dpi.set(GetDpiForWindow(hwnd).max(96));
            *state.fonts.borrow_mut() = Fonts::new(state.dpi.get());
            state.preset.set(c.preset);
            state.selected.set(Design::selected(c));
            let attr = 1u32;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(20),
                (&attr as *const u32).cast(),
                4,
            );
            let pinned = match CreateWindowExW(
                WS_EX_CONTROLPARENT,
                BODY,
                PCWSTR(wide(tr(TextId::PinnedPanel)).as_ptr()),
                WS_CHILD | WS_CLIPCHILDREN,
                0,
                0,
                1,
                1,
                Some(hwnd),
                None,
                Some(ins),
                Some(ptr),
            ) {
                Ok(x) => x,
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    return Err(e.to_string());
                }
            };
            state.pinned.set(pinned);
            let body = match CreateWindowExW(
                WS_EX_CONTROLPARENT,
                BODY,
                PCWSTR(wide(tr(TextId::Settings)).as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_VSCROLL,
                0,
                0,
                1,
                1,
                Some(hwnd),
                None,
                Some(ins),
                Some(ptr),
            ) {
                Ok(x) => x,
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    return Err(e.to_string());
                }
            };
            // Explicit window-specific icons also cover Shell/DWM queries that don't
            // use the class icon fallback; send while still hidden.
            let _ = send(hwnd, WM_SETICON, ICON_BIG as usize, classes.big.0 as _);
            let _ = send(hwnd, WM_SETICON, ICON_SMALL as usize, classes.small.0 as _);
            let mut u = Self {
                state,
                hwnd,
                pinned,
                body,
                nav: vec![],
                apply: HWND::default(),
                cancel: HWND::default(),
                classes,
                tray_enabled,
                form: Form::new(),
                draft: c.clone(),
                saved: c.clone(),
                monitors: m.to_vec(),
                packs: vec![],
                presets: vec![],
                stats: Default::default(),
                hex_input: hex(c.color),
                fps_input: c.fps_limit.to_string(),
                name_input: String::new(),
                selection: 0,
                reset_armed: false,
                studio: Studio::new(c),
                commands: vec![],
            };
            for (i, v) in NAV.iter().enumerate() {
                u.nav.push(create(
                    hwnd,
                    w!("BUTTON"),
                    tr(v.0),
                    WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                    WINDOW_EX_STYLE(0),
                    101 + i as i32,
                )?);
            }
            u.cancel = create(
                hwnd,
                w!("BUTTON"),
                tr(TextId::ButtonCancel),
                WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                WINDOW_EX_STYLE(0),
                CANCEL,
            )?;
            u.apply = create(
                hwnd,
                w!("BUTTON"),
                tr(TextId::ButtonApply),
                WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                WINDOW_EX_STYLE(0),
                APPLY,
            )?;
            u.rebuild()?;
            SETTINGS.with(|v| v.set(hwnd));
            if tray_enabled && !tray::set_icon(hwnd, u.classes.small, true) {
                return Err(tr(TextId::ErrTrayIcon).into());
            }
            Ok(u)
        }
    }
    pub fn reset_clicks(&self) {
        self.state.clicks.borrow_mut().reset();
    }
    pub fn click_sample(&self, on: bool, c: &Config) -> Result<(bool, f32, crate::input::ClickPulse), String> {
        let mut clicks = self.state.clicks.borrow_mut();
        clicks.enable(
            self.hwnd,
            on && (c.react_clicks || c.spontaneous_anger_enabled()),
            c.click_recovery,
        )?;
        let (activity, stress) = clicks.sample(c);
        Ok((activity, stress, clicks.pulse()))
    }
    pub fn foreground(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd }
    }
    pub fn catalog_visible(&self) -> bool {
        self.state.page.get() == CATALOG
            && unsafe { IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() }
    }
    /// At most one static GPU readback per pass. The DIBs survive navigation and DPI changes.
    pub fn next_card(&self) -> Option<usize> {
        self.state
            .cards
            .borrow()
            .iter()
            .position(|v| matches!(v, preview::Preview::Waiting))
    }
    pub fn cache_card(&self, i: usize, pixels: Vec<u8>) {
        self.state.cards.borrow_mut()[i] = preview::Preview::from_rgba(384, 192, pixels);
        if let Some(h) = self.get(CARD + i as i32) {
            unsafe { redraw(h) }
        }
    }
    pub fn invalidate_card(&self, i: usize) {
        if let Some(card) = self.state.cards.borrow_mut().get_mut(i) {
            *card = preview::Preview::Waiting;
        }
        if let Some(h) = self.get(CARD + i as i32) {
            unsafe { redraw(h) }
        }
    }
    pub fn restore_selection(&mut self) {
        self.restore_studio_selection();
        if let Some(h) = self.get(PACK) {
            let index = self
                .saved
                .eye_pack
                .as_ref()
                .and_then(|id| {
                    self.packs
                        .iter()
                        .position(|p| p.id.eq_ignore_ascii_case(id))
                })
                .map_or(0, |i| i + 1);
            unsafe {
                send(h, CB_SETCURSEL, index, 0);
            }
        }
    }
    pub fn show_settings(&mut self) {
        unsafe {
            if !self.preview_visible() && self.state.page.get() == STUDIO {
                self.state.preview_needed.set(true);
            }
            let _ = ShowWindow(self.hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(self.hwnd);
            if self.state.page.get() == MONITOR {
                self.update_stats();
            }
        }
    }
    pub fn show_performance(&mut self) {
        self.go(MONITOR);
        self.show_settings();
    }
    pub fn notify(&mut self, message: &str) {
        self.status(message);
        if self.tray_enabled && unsafe { !IsWindowVisible(self.hwnd).as_bool() } {
            unsafe { tray::message(self.hwnd, message) }
        }
    }
    pub fn sync(&mut self, c: &Config, m: &[MonitorInfo], paused: bool, presets: &[String]) {
        let locale_changed = self.saved.language != c.language;
        if locale_changed {
            i18n::set(c.language);
            self.saved.language = c.language;
            self.draft.language = c.language;
            self.reset_armed = false;
            self.studio.reset_confirm = 0;
            self.status("");
            unsafe {
                put(self.hwnd, tr(TextId::WindowTitle));
                put(self.pinned, tr(TextId::PinnedPanel));
                put(self.body, tr(TextId::Settings));
                for (i, h) in self.nav.iter().enumerate() { put(*h, tr(NAV[i].0)); }
                put(self.apply, tr(TextId::ButtonApply));
                put(self.cancel, tr(TextId::ButtonCancel));
                if self.tray_enabled { tray::update_tip(self.hwnd); }
            }
        }
        let changed = self.saved != *c;
        let reset_finished = self
            .studio
            .reset_pending
            .take()
            .is_some_and(|key| key == c.design_key());
        let mon = self.monitors != m;
        let profiles = self.presets != presets;
        let pause_changed = self.state.paused.replace(paused) != paused;
        self.state.preset.set(c.preset);
        self.state.selected.set(Design::selected(c));
        if pause_changed {
            if let Some(h) = self.get(PAUSE) {
                unsafe {
                    put(
                        h,
                        if paused {
                            tr(TextId::Resume)
                        } else {
                            tr(TextId::Pause)
                        },
                    )
                }
            }
        }
        if changed || reset_finished {
            self.cancel_look_reset();
            self.request_preview();
            if self.saved.design_key() != c.design_key() {
                self.studio.copy_key = None;
                self.form.scroll = 0;
                self.state.preview.replace(preview::Preview::Waiting);
            }
            self.saved = c.clone();
            if reset_finished {
                // The locally reset draft contains only the factory look plus any
                // still-unapplied global values; no unrelated setting was committed.
                let pending = self.draft != *c
                    || self.fps_input != c.fps_limit.to_string()
                    || self.hex_input != hex(c.color)
                    || self.studio.tint != hex(c.material.tint);
                self.state.dirty.set(pending);
                self.status(if pending {
                    tr(TextId::StatusRestoredUnapplied)
                } else {
                    tr(TextId::StatusOriginalRestored)
                });
            } else {
                self.studio.tint = hex(c.material.tint);
                self.draft = c.clone();
                self.hex_input = hex(c.color);
                self.fps_input = c.fps_limit.to_string();
                self.state.dirty.set(false);
            }
        }
        if mon {
            self.monitors = m.to_vec();
        }
        if profiles {
            self.presets = presets.to_vec();
            self.selection = self.selection.clamp(0, (presets.len() as i32 - 1).max(0));
        }
        if !locale_changed && (changed || reset_finished) && self.state.page.get() == CATALOG {
            self.update_catalog_link();
            // Keep the focused HWND alive through a selection.
            for c in &self.form.controls {
                unsafe { redraw(c.h) }
            }
        } else if locale_changed
            || changed
            || reset_finished
            || (mon && self.state.page.get() == SYSTEM)
            || (profiles && self.state.page.get() == PROFILES)
        {
            if let Err(e) = self.rebuild() {
                self.status(&e)
            }
        }
        unsafe { redraw(self.hwnd) }
    }
    pub fn set_eye_packs(&mut self, packs: &[EyePackInfo]) {
        if self.packs != packs {
            self.packs = packs.to_vec();
            if matches!(self.state.page.get(), PROFILES | STUDIO | CATALOG) {
                if let Err(e) = self.rebuild() {
                    self.status(&e)
                }
            }
        }
    }
    pub fn set_stats(&mut self, s: PerfSnapshot) {
        self.stats = s;
        if self.state.page.get() == MONITOR && unsafe { IsWindowVisible(self.hwnd).as_bool() } {
            self.update_stats()
        }
    }
    fn status(&self, s: &str) {
        *self.state.status.borrow_mut() = s.into();
        unsafe { redraw(self.hwnd) }
    }
    /// A preview is requested only for a visible editor. No clone/allocation on idle frames.
    pub fn preview_visible(&self) -> bool {
        self.state.page.get() == STUDIO
            && unsafe { IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() }
    }
    /// Returns at most one latest draft. The runtime debounces and renders using its active shader.
    pub fn take_preview_request(&mut self) -> Option<(Config, PreviewPose)> {
        if !self.state.preview_needed.get() || !self.preview_visible() {
            return None;
        }
        self.state.preview_needed.set(false);
        // Keep the previous image during intermediate invalid HEX entry.
        let color = read_hex(&self.hex_input)?;
        let mut c = self.draft.clone();
        if self.hex_input != hex(self.saved.color) {
            c.color = color;
        }
        if self.studio.tint != hex(self.saved.material.tint) {
            c.material.tint = read_hex(&self.studio.tint)?;
        }
        let pose = if self.state.page.get() == STUDIO && self.state.studio_section.get() != 0 {
            // Macro framing for texture/motion/transfer; OPTICS shows actual desktop scale & pos.
            c.position = [0.5, 0.5];
            c.size = 1.48;
            self.studio.pose
        } else if self.state.page.get() == STUDIO {
            self.studio.pose
        } else {
            PreviewPose::Center
        };
        Some((c, pose))
    }
    pub fn set_preview_rgba(&mut self, width: u32, height: u32, bytes: Vec<u8>) {
        // Swap in-place and move the buffer; painting borrows only, never copies.
        self.state
            .preview
            .replace(preview::Preview::from_rgba(width, height, bytes));
        if let Some(h) = self.get(PREVIEW) {
            unsafe { redraw(h) }
        }
    }
    pub fn request_preview(&self) {
        self.state.preview_needed.set(true);
    }
    fn dirty(&mut self) {
        self.cancel_look_reset();
        self.state.dirty.set(true);
        self.status("");
        self.request_preview();
        unsafe {
            let _ = ShowWindow(self.cancel, SW_SHOWNOACTIVATE);
            redraw(self.hwnd);
        }
    }
    fn get(&self, id: i32) -> Option<HWND> {
        self.form.controls.iter().find(|c| c.id == id).map(|c| c.h)
    }
    fn go(&mut self, n: usize) {
        if n >= NAV.len() || self.state.page.get() == n {
            return;
        }
        self.reset_armed = false;
        self.studio.reset_confirm = 0;
        self.status("");
        self.state.page.set(n);
        if n == STUDIO {
            self.request_preview();
        }
        self.form.scroll = 0;
        if let Err(e) = self.rebuild() {
            self.status(&e)
        }
    }
    unsafe fn field_in(
        &mut self,
        parent: HWND,
        id: i32,
        class: PCWSTR,
        text: &str,
        style: u32,
        tab: bool,
        left: i32,
        right: i32,
        y: i32,
        height: i32,
        pinned: bool,
    ) -> Result<HWND, String> {
        let h = create(
            parent,
            class,
            text,
            WINDOW_STYLE(style) | if tab { WS_TABSTOP } else { WINDOW_STYLE(0) },
            WINDOW_EX_STYLE(0),
            id,
        )?;
        self.form.controls.push(Child {
            h,
            id,
            left,
            right,
            y,
            height,
            pinned,
        });
        let font = self.state.fonts.borrow();
        let f = if id >= 3000 { font.mono } else { font.normal };
        send(h, WM_SETFONT, f.0 as usize, 0);
        let _ = SetWindowTheme(h, w!("DarkMode_Explorer"), None);
        Ok(h)
    }
    unsafe fn field(
        &mut self,
        id: i32,
        class: PCWSTR,
        text: &str,
        style: u32,
        tab: bool,
        left: i32,
        right: i32,
        y: i32,
        height: i32,
    ) -> Result<HWND, String> {
        self.field_in(self.body, id, class, text, style, tab, left, right, y, height, false)
    }
    unsafe fn pinned_label(
        &mut self,
        id: i32,
        s: &str,
        l: i32,
        r: i32,
        y: i32,
    ) -> Result<(), String> {
        self.field_in(self.pinned, id, w!("STATIC"), s, 0x0200, false, l, r, y, 27, true)?;
        Ok(())
    }
    fn label(&mut self, id: i32, s: &str, l: i32, r: i32, y: i32) -> Result<(), String> {
        unsafe { self.field(id, w!("STATIC"), s, 0x0200, false, l, r, y, 27)? };
        Ok(())
    }
    fn group(&mut self, s: &str, y: i32) -> Result<(), String> {
        self.label(3000 + y, s, 0, 100, y)
    }
    fn is_slider_modified(&self, i: usize) -> bool {
        let mut d = self.draft.clone();
        let mut s = self.saved.clone();
        (*slider(&mut d, i) - *slider(&mut s, i)).abs() > 1e-4
    }
    fn range(&mut self, i: usize, y: i32) -> Result<(), String> {
        unsafe {
            let (base_name, lo, hi) = SLIDERS[i];
            let base_name = tr(base_name);
            let val = *slider(&mut self.draft, i);
            let label = if self.is_slider_modified(i) {
                format!("{base_name} *")
            } else {
                base_name.to_owned()
            };
            self.label(600 + i as i32, &label, 0, 35, y)?;
            let h = self.field(
                MOTION + i as i32,
                w!("msctls_trackbar32"),
                base_name,
                (TBS_HORZ | TBS_NOTICKS) as u32,
                true,
                36,
                81,
                y,
                27,
            )?;
            send(h, TBM_SETRANGEMIN, 0, 0);
            send(h, TBM_SETRANGEMAX, 0, 1000);
            send(h, TBM_SETPAGESIZE, 0, 50);
            send(
                h,
                TBM_SETPOS,
                1,
                (studio::slider_pos(i, lo, hi, val) * 1000.).round() as isize,
            );
            self.label(VALUE + i as i32, &studio::value(i, val), 83, 100, y)?;
            Ok(())
        }
    }
    fn check(&mut self, i: usize, y: i32, l: i32, r: i32) -> Result<(), String> {
        unsafe {
            let v = *toggle(&mut self.draft, i);
            let h = self.field(
                FEATURE + i as i32,
                w!("BUTTON"),
                tr(CHECKS[i]),
                BS_AUTOCHECKBOX as u32,
                true,
                l,
                r,
                y,
                27,
            )?;
            // Native check state, name and keyboard action remain exposed to UI Automation.
            send(h, BM_SETCHECK, usize::from(v), 0);
            Ok(())
        }
    }
    fn edit(&mut self, id: i32, label: &str, value: &str, y: i32, num: bool) -> Result<(), String> {
        unsafe {
            self.label(700 + id, label, 0, 35, y)?;
            let mut style = WS_BORDER.0 | ES_AUTOHSCROLL as u32;
            if num {
                style |= ES_NUMBER as u32
            }
            let h = self.field(id, w!("EDIT"), value, style, true, 36, 98, y, 27)?;
            send(
                h,
                EM_SETLIMITTEXT,
                if id == HEX || id == TINT_HEX {
                    7
                } else if num {
                    3
                } else {
                    54
                },
                0,
            );
            Ok(())
        }
    }
    fn combo(
        &mut self,
        id: i32,
        label: &str,
        list: &[String],
        selected: i32,
        y: i32,
    ) -> Result<(), String> {
        unsafe {
            self.label(700 + id, label, 0, 35, y)?;
            let h = self.field(
                id,
                w!("COMBOBOX"),
                "",
                (CBS_DROPDOWNLIST | CBS_HASSTRINGS | CBS_OWNERDRAWFIXED) as u32 | WS_VSCROLL.0,
                true,
                36,
                98,
                y,
                170,
            )?;
            for s in list {
                let v = wide(s);
                send(h, CB_ADDSTRING, 0, v.as_ptr() as isize);
            }
            if !list.is_empty() {
                send(h, CB_SETCURSEL, selected as usize, 0);
            }
            Ok(())
        }
    }
    fn button(&mut self, id: i32, label: &str, l: i32, r: i32, y: i32) -> Result<(), String> {
        unsafe {
            self.field(
                id,
                w!("BUTTON"),
                label,
                BS_OWNERDRAW as u32,
                true,
                l,
                r,
                y,
                31,
            )?
        };
        Ok(())
    }
    fn rebuild(&mut self) -> Result<(), String> {
        unsafe {
            let is_studio = self.state.page.get() == STUDIO;
            let _ = ShowWindow(
                self.pinned,
                if is_studio { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
            let _ = ShowWindow(
                self.apply,
                if self.state.page.get() == CATALOG {
                    SW_HIDE
                } else {
                    SW_SHOWNOACTIVATE
                },
            );
            let _ = ShowWindow(
                self.cancel,
                if self.state.page.get() != CATALOG && self.state.dirty.get() {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_HIDE
                },
            );
            let focus = windows::Win32::UI::Input::KeyboardAndMouse::GetFocus();
            let old_focus = self
                .form
                .controls
                .iter()
                .find(|item| item.h == focus)
                .map(|item| item.id);
            for c in self.form.controls.drain(..) {
                let _ = DestroyWindow(c.h);
            }
            match self.state.page.get() {
                CATALOG => {
                    self.button(OPEN_STUDIO, &self.studio_link(), 0, 68, 0)?;
                    self.button(RESET_LOOK, self.reset_text(RESET_LOOK), 70, 100, 0)?;
                    for (i, d) in Design::ALL.iter().enumerate() {
                        let x = (i % 3) as i32 * 34;
                        self.field(
                            CARD + i as i32,
                            w!("BUTTON"),
                            d.name,
                            BS_OWNERDRAW as u32,
                            true,
                            x,
                            x + 32,
                            40 + (i / 3) as i32 * 136,
                            128,
                        )?;
                    }
                    let mut y = 454;
                    self.button(
                        COLLAPSE,
                        if self.studio.packs_open {
                            tr(TextId::FoldPacksOpen)
                        } else {
                            tr(TextId::FoldPacksClosed)
                        },
                        0,
                        100,
                        y,
                    )?;
                    y += 38;
                    if self.studio.packs_open {
                        let mut packs = vec![tr(TextId::BuiltinLook).to_string()];
                        packs.extend(self.packs.iter().map(|p| {
                            if p.material_abi >= 2 {
                                p.name.clone()
                            } else {
                                format!("{} [v1 LOCKED]", p.name)
                            }
                        }));
                        let active = self
                            .draft
                            .eye_pack
                            .as_ref()
                            .and_then(|id| self.packs.iter().position(|p| &p.id == id))
                            .map_or(0, |i| i as i32 + 1);
                        self.combo(PACK, tr(TextId::ActivePack), &packs, active, y)?;
                        y += 36;
                        self.button(RELOAD_PACK, tr(TextId::ButtonReload), 0, 32, y)?;
                        self.button(OPEN_PACK, tr(TextId::ButtonFolder), 34, 66, y)?;
                        self.button(219, tr(TextId::ButtonProfiles), 68, 100, y)?;
                        y += 40;
                    }
                    self.form.extent = y + 8;
                }
                STUDIO => self.build_studio()?,
                PROFILES => {
                    self.group(tr(TextId::SectionEyePacks), 6)?;
                    let mut packs = vec![tr(TextId::NoCustomPack).to_string()];
                    packs.extend(self.packs.iter().map(|p| {
                        if p.material_abi >= 2 {
                            p.name.clone()
                        } else {
                            format!("{} [v1 LOCKED]", p.name)
                        }
                    }));
                    let active = self
                        .draft
                        .eye_pack
                        .as_ref()
                        .and_then(|id| self.packs.iter().position(|p| &p.id == id))
                        .map_or(0, |i| i as i32 + 1);
                    self.combo(PACK, tr(TextId::EyePack), &packs, active, 38)?;
                    self.button(RELOAD_PACK, tr(TextId::ButtonReloadPacks), 0, 49, 76)?;
                    self.button(OPEN_PACK, tr(TextId::ButtonOpenFolder), 51, 100, 76)?;
                    self.group(tr(TextId::SectionProfiles), 122)?;
                    self.edit(NAME, tr(TextId::ProfileName), &self.name_input.clone(), 154, false)?;
                    self.button(SAVE, tr(TextId::ButtonSaveProfile), 36, 98, 189)?;
                    self.combo(
                        LOAD,
                        tr(TextId::Load),
                        &self.presets.clone(),
                        self.selection,
                        230,
                    )?;
                    self.button(212, tr(TextId::ButtonLoadProfile), 36, 98, 265)?;
                    let mut y = 312;
                    self.button(
                        COLLAPSE + 4,
                        if self.studio.reset_open {
                            tr(TextId::FoldResetOpen)
                        } else {
                            tr(TextId::FoldResetClosed)
                        },
                        0,
                        100,
                        y,
                    )?;
                    y += 38;
                    if self.studio.reset_open {
                        self.button(
                            RESET,
                            if self.reset_armed {
                                tr(TextId::ButtonConfirmReset)
                            } else {
                                tr(TextId::ButtonResetApp)
                            },
                            0,
                            100,
                            y,
                        )?;
                        y += 40;
                    }
                    self.form.extent = y + 10;
                }
                SYSTEM => {
                    self.group(tr(TextId::SectionLanguage), 6)?;
                    self.combo(
                        LANGUAGE,
                        "Language / Язык",
                        &["English".into(), "Русский".into()],
                        if self.draft.language == Language::Russian { 1 } else { 0 },
                        38,
                    )?;
                    self.group(tr(TextId::SectionPerformance), 82)?;
                    let mode = MODES
                        .iter()
                        .position(|m| *m == self.draft.performance_mode)
                        .unwrap_or(1);
                    self.combo(
                        MODE,
                        tr(TextId::GpuMode),
                        &[
                            tr(TextId::QualityEco).into(),
                            tr(TextId::QualityBalanced).into(),
                            tr(TextId::QualityHigh).into(),
                            tr(TextId::QualityAdaptive).into(),
                        ],
                        mode as i32,
                        114,
                    )?;
                    self.edit(FPS, tr(TextId::FpsLimit), &self.fps_input.clone(), 150, true)?;
                    self.range(11, 186)?;
                    self.group(tr(TextId::SectionDisplays), 226)?;
                    let label = if self.draft.monitors.is_empty() {
                        tr(TextId::ButtonDisplaysSelected)
                    } else {
                        tr(TextId::ButtonSelectDisplays)
                    };
                    self.button(ALL, label, 0, 100, 258)?;
                    let count = self.monitors.len();
                    let lh = (count.clamp(2, 5) * 23 + 5) as i32;
                    let h = self.field(
                        MON,
                        w!("LISTBOX"),
                        "",
                        LBS_MULTIPLESEL as u32
                            | LBS_NOTIFY as u32
                            | LBS_NOINTEGRALHEIGHT as u32
                            | WS_BORDER.0
                            | WS_VSCROLL.0,
                        true,
                        0,
                        100,
                        296,
                        lh,
                    )?;
                    for (i, m) in self.monitors.iter().enumerate() {
                        let v = wide(&lfmt!("{}  ·  {}×{}  ·  {} Hz{}", "{}  ·  {}×{}  ·  {} Гц{}",
                            m.id,
                            m.width,
                            m.height,
                            m.refresh_hz,
                            if m.primary {
                                tr(TextId::DisplayPrimary)
                            } else {
                                ""
                            }
                        ));
                        send(h, LB_ADDSTRING, 0, v.as_ptr() as isize);
                        send(
                            h,
                            LB_SETSEL,
                            usize::from(
                                self.draft.monitors.is_empty()
                                    || self.draft.monitors.contains(&m.id),
                            ),
                            i as isize,
                        );
                    }
                    self.check(6, 308 + lh, 0, 100)?;
                    self.check(7, 340 + lh, 0, 100)?;
                    self.form.extent = 380 + lh;
                }
                MONITOR => {
                    self.group(tr(TextId::SectionTelemetry), 6)?;
                    for (i, label) in [
                        tr(TextId::MetricFrames),
                        tr(TextId::MetricCpuFrame),
                        tr(TextId::MetricCpuUsage),
                        tr(TextId::MetricMemory),
                        tr(TextId::MetricActiveDisplays),
                        tr(TextId::MetricPausedDisplays),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let y = 42 + i as i32 * 34;
                        self.label(800 + i as i32, label, 0, 58, y)?;
                        self.label(METRIC + i as i32, "—", 60, 100, y)?;
                    }
                    self.button(
                        PAUSE,
                        if self.state.paused.get() {
                            tr(TextId::ButtonResume)
                        } else {
                            tr(TextId::ButtonPause)
                        },
                        0,
                        56,
                        262,
                    )?;
                    self.form.extent = 308;
                    self.update_stats();
                }
                _ => {}
            }
            let font = self.state.fonts.borrow();
            for h in self.nav.iter().chain([&self.apply, &self.cancel]) {
                send(*h, WM_SETFONT, font.normal.0 as usize, 0);
                redraw(*h);
            }
            drop(font);
            self.layout();
            redraw(self.hwnd);
            redraw(self.pinned);
            redraw(self.body);
            if let Some(h) = old_focus.and_then(|id| self.get(id)) {
                let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(h));
            }
            Ok(())
        }
    }
    fn layout(&mut self) {
        unsafe {
            let d = self.state.dpi.get();
            let p = |v| pos(v, d);
            let mut client = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut client);
            let w = dp(client.right, d);
            let h = dp(client.bottom, d);
            let rail = rail(w);
            let (top, step, row) = nav_geometry(h);
            for (i, n) in self.nav.iter().enumerate() {
                let _ = MoveWindow(
                    *n,
                    p(8),
                    p(top + nav_order(i) * step),
                    p(rail - 16),
                    p(row),
                    true,
                );
            }
            let _ = MoveWindow(self.apply, p(w - 134), p(h - 44), p(114), p(30), true);
            let _ = MoveWindow(self.cancel, p(w - 252), p(h - 44), p(110), p(30), true);
            let content_x = p(rail + 20);
            let content_w = p((w - rail - 40).max(72));
            let is_studio = self.state.page.get() == STUDIO;
            let deck_h = if is_studio { PINNED_HEIGHT } else { 0 };
            let body_top = 94 + deck_h;
            let height = (h - body_top - 58).max(30);
            if is_studio {
                let _ = MoveWindow(self.pinned, content_x, p(94), content_w, p(deck_h), true);
            }
            let _ = MoveWindow(self.body, content_x, p(body_top), content_w, p(height), true);
            self.form.scroll = self
                .form
                .scroll
                .clamp(0, (self.form.extent - height).max(0));
            let si = SCROLLINFO {
                cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
                nMin: 0,
                nMax: self.form.extent.saturating_sub(1),
                nPage: height as u32,
                nPos: self.form.scroll,
                ..Default::default()
            };
            SetScrollInfo(self.body, SB_VERT, &si, true);
            let mut pr = RECT::default();
            let _ = GetClientRect(self.pinned, &mut pr);
            let mut cr = RECT::default();
            let _ = GetClientRect(self.body, &mut cr);
            for c in &self.form.controls {
                let (cw, cy) = if c.pinned {
                    (pr.right, p(c.y))
                } else {
                    (cr.right, p(c.y - self.form.scroll))
                };
                let _ = MoveWindow(
                    c.h,
                    cw * c.left / 100,
                    cy,
                    (cw * (c.right - c.left) / 100).max(1),
                    p(c.height),
                    true,
                );
            }
            redraw(self.hwnd);
        }
    }
    fn update_stats(&self) {
        let s = self.stats;
        let vs = [
            format!("{:.1} FPS", s.fps),
            lfmt!("{:.2} ms", "{:.2} мс", s.frame_ms),
            format!("{:.1} %", s.cpu_percent),
            lfmt!("{:.1} MB", "{:.1} МБ", s.memory_mb),
            s.active_monitors.to_string(),
            s.paused_monitors.to_string(),
        ];
        for (i, v) in vs.iter().enumerate() {
            if let Some(h) = self.get(METRIC + i as i32) {
                unsafe {
                    if get_text(h) != *v {
                        put(h, v);
                    }
                }
            }
        }
    }
    fn apply(&mut self) -> bool {
        self.cancel_look_reset();
        if self.hex_input != hex(self.saved.color) {
            let Some(c) = read_hex(&self.hex_input) else {
                self.status(tr(TextId::ErrHexColor));
                return false;
            };
            self.draft.color = c;
        }
        if self.studio.tint != hex(self.saved.material.tint) {
            let Some(tint) = read_hex(&self.studio.tint) else {
                self.status(tr(TextId::ErrTextureTint));
                return false;
            };
            self.draft.material.tint = tint;
        }
        let Ok(v) = self.fps_input.parse::<u32>() else {
            self.status(tr(TextId::ErrFpsLimit));
            return false;
        };
        if !(1..=240).contains(&v) {
            self.status(tr(TextId::ErrFpsLimit));
            return false;
        }
        self.draft.fps_limit = v;
        self.commands.push(UiCommand::Apply(self.draft.clone()));
        self.state.dirty.set(false);
        unsafe { let _ = ShowWindow(self.cancel, SW_HIDE); }
        self.status("");
        true
    }
    fn revert_draft(&mut self) {
        self.cancel_look_reset();
        self.draft = self.saved.clone();
        self.hex_input = hex(self.saved.color);
        self.fps_input = self.saved.fps_limit.to_string();
        self.studio.tint = hex(self.saved.material.tint);
        self.state.dirty.set(false);
        self.status(tr(TextId::StatusCancelled));
        self.request_preview();
        if let Err(e) = self.rebuild() {
            self.status(&e);
        }
    }
    fn cmd(&mut self, id: i32, code: u16) {
        unsafe {
            if (101..101 + NAV.len() as i32).contains(&id) && code == 0 {
                self.go((id - 101) as usize);
                return;
            }
            if id == APPLY && code == 0 {
                self.apply();
                return;
            }
            if id == CANCEL && code == 0 {
                self.revert_draft();
                return;
            }
            let Some(h) = self.get(id) else { return };
            if (COLLAPSE..COLLAPSE + 5).contains(&id) && code == 0 {
                match id - COLLAPSE {
                    0 => self.studio.packs_open = !self.studio.packs_open,
                    1 => self.studio.geom_open = !self.studio.geom_open,
                    2 => self.studio.persp_open = !self.studio.persp_open,
                    3 => self.studio.clicks_open = !self.studio.clicks_open,
                    _ => self.studio.reset_open = !self.studio.reset_open,
                }
                if let Err(e) = self.rebuild() {
                    self.status(&e);
                }
                return;
            }
            if self.studio_command(id, code, h) {
                return;
            }
            if (FEATURE..FEATURE + CHECKS.len() as i32).contains(&id) && code == 0 {
                *toggle(&mut self.draft, (id - FEATURE) as usize) = send(h, BM_GETCHECK, 0, 0) == 1;
                self.dirty();
                return;
            }
            if [HEX, FPS, NAME].contains(&id) && code as u32 == EN_CHANGE {
                let s = get_text(h);
                match id {
                    HEX => {
                        if self.hex_input != s {
                            self.hex_input = s;
                            self.dirty()
                        }
                    }
                    FPS => {
                        if self.fps_input != s {
                            self.fps_input = s;
                            self.dirty()
                        }
                    }
                    _ => self.name_input = s,
                };
                return;
            }
            if code == 0 && (CARD..CARD + Design::ALL.len() as i32).contains(&id) {
                if self.state.dirty.get() && !self.apply() {
                    return;
                }
                self.cancel_look_reset();
                self.status("");
                self.commands
                    .push(UiCommand::SelectDesign(Design::ALL[(id - CARD) as usize]));
                return;
            }
            if id == PACK && code as u32 == CBN_SELCHANGE {
                let i = send(h, CB_GETCURSEL, 0, 0);
                if i >= 0 {
                    if self.state.dirty.get() && !self.apply() {
                        self.restore_selection();
                        return;
                    }
                    if i == 0 {
                        self.commands.push(UiCommand::SelectEyePack(None))
                    } else if let Some(pack) = self.packs.get(i as usize - 1) {
                        self.commands
                            .push(UiCommand::SelectEyePack(Some(pack.id.clone())))
                    }
                }
                return;
            }
            if id == LANGUAGE && code as u32 == CBN_SELCHANGE {
                let language = match send(h, CB_GETCURSEL, 0, 0) {
                    0 => Language::English,
                    1 => Language::Russian,
                    _ => return,
                };
                if language != self.saved.language {
                    self.commands.push(UiCommand::SetLanguage(language));
                }
                return;
            }
            if id == MODE && code as u32 == CBN_SELCHANGE {
                if let Some(m) = MODES.get(send(h, CB_GETCURSEL, 0, 0) as usize) {
                    self.draft.performance_mode = *m;
                    self.dirty()
                }
                return;
            }
            if id == LOAD && code as u32 == CBN_SELCHANGE {
                self.selection = send(h, CB_GETCURSEL, 0, 0) as i32;
                return;
            }
            if id == MON && code as u32 == LBN_SELCHANGE {
                let picked: Vec<_> = self
                    .monitors
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| send(h, LB_GETSEL, *i, 0) > 0)
                    .map(|(_, m)| m.id.clone())
                    .collect();
                self.draft.monitors = if picked.len() == self.monitors.len() {
                    vec![]
                } else {
                    picked
                };
                if self.draft.monitors.is_empty() {
                    send(h, LB_SETSEL, 1, -1);
                }
                if let Some(b) = self.get(ALL) {
                    put(
                        b,
                        if self.draft.monitors.is_empty() {
                            tr(TextId::DisplaysSelected)
                        } else {
                            tr(TextId::SelectAllDisplays)
                        },
                    )
                }
                self.dirty();
                return;
            }
            if code != 0 {
                return;
            }
            match id {
                ALL => {
                    self.draft.monitors.clear();
                    if let Some(l) = self.get(MON) {
                        send(l, LB_SETSEL, 1, -1);
                    }
                    put(h, tr(TextId::DisplaysSelected));
                    self.dirty();
                }
                SAVE => {
                    let name = self.name_input.trim().to_owned();
                    if name.is_empty() {
                        self.status(tr(TextId::ErrProfileNameRequired))
                    } else if self.apply() {
                        self.commands.push(UiCommand::SavePreset(name));
                        self.status(tr(TextId::StatusProfileQueued));
                    }
                }
                212 => {
                    if let Some(name) = self.presets.get(self.selection as usize) {
                        self.commands.push(UiCommand::LoadPreset(name.clone()))
                    } else {
                        self.status(tr(TextId::EmptyProfiles))
                    }
                }
                RESET => {
                    if self.reset_armed {
                        self.reset_armed = false;
                        put(h, tr(TextId::ResetApp));
                        self.commands.push(UiCommand::Reset)
                    } else {
                        self.reset_armed = true;
                        put(h, tr(TextId::ConfirmAppReset));
                        self.status(tr(TextId::ConfirmResetSettings));
                    }
                }
                219 => self.go(PROFILES),
                RELOAD_PACK => self.commands.push(UiCommand::ReloadEyePacks),
                OPEN_PACK => self.commands.push(UiCommand::OpenEyeFolder),
                PAUSE => self.commands.push(UiCommand::PauseToggle),
                _ => {}
            }
        }
    }
    pub fn take_commands(&mut self) -> Vec<UiCommand> {
        let events = std::mem::take(&mut *self.state.events.borrow_mut());
        let mut layout = false;
        for e in events {
            match e {
                Event::Layout => layout = true,
                Event::Dpi => unsafe {
                    self.state.dpi.set(GetDpiForWindow(self.hwnd).max(96));
                    let old = self.state.fonts.replace(Fonts::new(self.state.dpi.get()));
                    if let Err(e) = self.rebuild() {
                        self.status(&e)
                    }
                    drop(old);
                },
                Event::Scroll(v) => {
                    self.form.scroll = match v {
                        -10001 => self.form.scroll - 54,
                        -10002 => self.form.scroll + 54,
                        _ => v,
                    };
                    layout = true
                }
                Event::Cmd(id, code) => self.cmd(id, code),
                Event::Slide(id) if (MOTION..MOTION + SLIDERS.len() as i32).contains(&id) => {
                    if let Some(h) = self.get(id) {
                        let i = (id - MOTION) as usize;
                        let (_, lo, hi) = SLIDERS[i];
                        let v = studio::slider_value(
                            i,
                            lo,
                            hi,
                            unsafe {
                                send(h, WM_USER, 0, 0) /* TBM_GETPOS */
                            } as f32
                                / 1000.,
                        );
                        let changed = *slider(&mut self.draft, i) != v;
                        *slider(&mut self.draft, i) = v;
                        if let Some(h) = self.get(VALUE + i as i32) {
                            unsafe { put(h, &studio::value(i, v)) }
                        }
                        if let Some(lbl_h) = self.get(600 + i as i32) {
                            let base_name = tr(SLIDERS[i].0);
                            let txt = if self.is_slider_modified(i) {
                                format!("{base_name} *")
                            } else {
                                base_name.to_owned()
                            };
                            unsafe { put(lbl_h, &txt) }
                        }
                        if changed {
                            self.dirty();
                        }
                    }
                }
                Event::Show => self.commands.push(UiCommand::ShowSettings),
                Event::RestoreTray => {
                    if self.tray_enabled {
                        unsafe {
                            tray::set_icon(self.hwnd, self.classes.small, true);
                        }
                    }
                }
                Event::Tray => {
                    if let Some(c) =
                        unsafe { tray::popup(self.hwnd, self.state.paused.get(), &self.saved) }
                    {
                        if !matches!(c, UiCommand::SelectDesign(_))
                            || !self.state.dirty.get()
                            || self.apply()
                        {
                            self.cancel_look_reset();
                            self.commands.push(c)
                        }
                    }
                }
                _ => {}
            }
        }
        if layout {
            self.layout()
        }
        std::mem::take(&mut self.commands)
    }
}
impl Drop for Ui {
    fn drop(&mut self) {
        unsafe {
            SETTINGS.with(|v| {
                if v.get() == self.hwnd {
                    v.set(HWND::default())
                }
            });
            if self.tray_enabled {
                tray::set_icon(self.hwnd, self.classes.small, false);
            }
            let _ = DestroyWindow(self.hwnd);
            // Classes drops after this HWND and the Shell notification icon.
        }
    }
}

#[allow(dead_code)]
#[path = "ui/probe.rs"]
pub(crate) mod probe;
#[allow(unused_imports)]
pub use probe::hidden_probe;
