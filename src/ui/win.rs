//! Native chrome and event routing. No hook, polling thread or secondary event loop.
use super::*;
use std::cell::{Cell, RefCell};
use windows::core::{w, PCWSTR};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS};

pub(super) const MAIN: PCWSTR = w!("VoidEye.ControlDeck.1");
pub(super) const BODY: PCWSTR = w!("VoidEye.Form.1");
pub(super) const TRAY_MSG: u32 = WM_APP + 24;
// Obsidian Anomalous-Object Console palette
pub(super) const BG: u32 = 0x090b0d;
pub(super) const SIDE: u32 = 0x050608;
pub(super) const FIELD: u32 = 0x11151b;
pub(super) const CARD_BG: u32 = 0x0b0e12;
pub(super) const LINE: u32 = 0x222933;
pub(super) const FG: u32 = 0xe6edf3;

// Every main settings HWND and its class have an independent, valid large/small
// icon before the window is shown. Class registrations own the icons until after
// the HWND is destroyed; the tray merely borrows the small handle.
pub(super) struct Classes {
    ins: HINSTANCE,
    pub big: HICON,
    pub small: HICON,
    main: bool,
    body: bool,
}
impl Classes {
    pub unsafe fn register(ins: HINSTANCE, cursor: HCURSOR) -> Result<Self, String> {
        let mut classes = Self {
            ins,
            big: HICON::default(),
            small: HICON::default(),
            main: false,
            body: false,
        };
        classes.big = tray::resource_icon(
            ins,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
        )?;
        classes.small = tray::resource_icon(
            ins,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
        )?;
        for (i, class) in [MAIN, BODY].into_iter().enumerate() {
            let main = i == 0;
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd),
                hInstance: ins,
                hCursor: cursor,
                hIcon: if main { classes.big } else { HICON::default() },
                hIconSm: if main {
                    classes.small
                } else {
                    HICON::default()
                },
                lpszClassName: class,
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 {
                return Err(format!(
                    "VoidEye window class: {}",
                    windows::core::Error::from_win32()
                ));
            }
            if main {
                classes.main = true
            } else {
                classes.body = true
            }
        }
        Ok(classes)
    }
}
impl Drop for Classes {
    fn drop(&mut self) {
        unsafe {
            if self.body {
                let _ = UnregisterClassW(BODY, Some(self.ins));
            }
            // If unwinding ever leaves a live HWND, leave its class handles valid
            // for the process lifetime instead of destroying an in-use HICON.
            if !self.main || UnregisterClassW(MAIN, Some(self.ins)).is_ok() {
                for icon in [self.big, self.small] {
                    if !icon.is_invalid() {
                        let _ = DestroyIcon(icon);
                    }
                }
            }
        }
    }
}
pub(super) const MUTED: u32 = 0x8b98a8;
pub(super) const FAINT: u32 = 0x5c6876;
pub(super) fn rgb(n: u32) -> COLORREF {
    COLORREF(((n >> 16) & 255) | (n & 0xff00) | ((n & 255) << 16))
}
pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub(super) fn pos(v: i32, dpi: u32) -> i32 {
    ((i64::from(v) * i64::from(dpi) + 48) / 96) as i32
}
pub(super) fn dp(v: i32, dpi: u32) -> i32 {
    (i64::from(v) * 96 / i64::from(dpi.max(1))) as i32
}
pub(super) fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
pub(super) fn mix(a: u32, b: u32, t: u32) -> u32 {
    let c = |s: u32| ((((a >> s) & 255) * (100 - t) + ((b >> s) & 255) * t) / 100) << s;
    c(0) | c(8) | c(16)
}
pub(super) fn accent(p: Preset) -> u32 {
    match p {
        Preset::Original => 0xf19b88,
        Preset::Crimson => 0xff7390,
        Preset::Terminal => 0x82e6a8,
        Preset::Void => 0xbca0ff,
        Preset::Corrupted => 0xffb873,
        Preset::Abyss => 0x6ad4e8,
    }
}
pub(super) unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    let brush = HBRUSH(GetStockObject(DC_BRUSH).0);
    SetDCBrushColor(dc, rgb(c));
    FillRect(dc, &r, brush);
}
pub(super) unsafe fn text_at(
    dc: HDC,
    r: RECT,
    s: &str,
    font: HFONT,
    c: u32,
    flags: DRAW_TEXT_FORMAT,
) {
    let old = SelectObject(dc, HGDIOBJ(font.0));
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, rgb(c));
    let mut chars: Vec<u16> = s.encode_utf16().collect();
    let mut area = r;
    DrawTextW(dc, &mut chars, &mut area, flags | DT_NOPREFIX);
    SelectObject(dc, old);
}
pub(super) struct Fonts {
    pub normal: HFONT,
    pub bold: HFONT,
    pub title: HFONT,
    pub mono: HFONT,
}
impl Fonts {
    pub unsafe fn new(d: u32) -> Self {
        let f = |face: &str, size, weight| {
            let v = wide(face);
            CreateFontW(
                -pos(size, d),
                0,
                0,
                0,
                weight,
                false as u32,
                false as u32,
                false as u32,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                PCWSTR(v.as_ptr()),
            )
        };
        Self {
            normal: f("Consolas", 13, 400),
            bold: f("Consolas", 13, 700),
            title: f("Consolas", 19, 700),
            mono: f("Consolas", 11, 400),
        }
    }
}
impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for h in [self.normal, self.bold, self.title, self.mono] {
                if !h.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(h.0));
                }
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) enum Event {
    Layout,
    Dpi,
    Cmd(i32, u16),
    Slide(i32),
    Scroll(i32),
    Tray,
    Show,
    RestoreTray,
}
pub(super) struct State {
    pub main: Cell<HWND>,
    pub pinned: Cell<HWND>,
    pub page: Cell<usize>,
    pub preset: Cell<Preset>,
    pub selected: Cell<Option<Design>>,
    pub studio_section: Cell<usize>,
    pub preview_pose: Cell<usize>,
    pub cards: RefCell<[preview::Preview; Design::ALL.len()]>,
    pub clicks: RefCell<crate::input::Clicks>,
    pub dpi: Cell<u32>,
    pub paused: Cell<bool>,
    pub preview: RefCell<preview::Preview>,
    pub preview_needed: Cell<bool>,
    minimized: Cell<bool>,
    pub dirty: Cell<bool>,
    pub fonts: RefCell<Fonts>,
    pub status: RefCell<String>,
    pub events: RefCell<Vec<Event>>,
    pub taskbar: u32,
    pub showmsg: u32,
    pub bg: HBRUSH,
    pub side: HBRUSH,
    pub field: HBRUSH,
}
impl State {
    pub unsafe fn new() -> Self {
        Self {
            main: Cell::new(HWND::default()),
            pinned: Cell::new(HWND::default()),
            page: Cell::new(CATALOG),
            selected: Cell::new(None),
            studio_section: Cell::new(0),
            preview_pose: Cell::new(0),
            cards: RefCell::new(std::array::from_fn(|_| preview::Preview::Waiting)),
            clicks: Default::default(),
            preset: Cell::new(Preset::Original),
            dpi: Cell::new(96),
            paused: Cell::new(false),
            preview: RefCell::new(preview::Preview::Waiting),
            preview_needed: Cell::new(true),
            minimized: Cell::new(false),
            dirty: Cell::new(false),
            fonts: RefCell::new(Fonts::new(96)),
            status: RefCell::new(String::new()),
            events: RefCell::new(vec![]),
            taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
            showmsg: RegisterWindowMessageW(w!("VoidEye.ShowSettings.1")),
            bg: CreateSolidBrush(rgb(BG)),
            side: CreateSolidBrush(rgb(SIDE)),
            field: CreateSolidBrush(rgb(FIELD)),
        }
    }
    pub fn push(&self, e: Event) {
        self.events.borrow_mut().push(e);
    }
}
impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.bg.0));
            let _ = DeleteObject(HGDIOBJ(self.side.0));
            let _ = DeleteObject(HGDIOBJ(self.field.0));
        }
    }
}
// 5 consolidated console modules (replacing the 8 fragmented pages)
pub(super) const NAV: [(&str, &str, &str); 5] = [
    (
        "[01] ОБРАЗЫ",
        "ОБРАЗЫ",
        "Каталог GPU-превью. Клик сразу применяет образ.",
    ),
    (
        "[02] РЕДАКТОР",
        "РЕДАКТОР ОБРАЗА",
        "Закреплённое превью. Живое обновление настроек.",
    ),
    (
        "[03] ПРОФИЛИ",
        "ПРОФИЛИ И ПАКЕТЫ",
        "Локальные Eye Packs и сохранённые пресеты.",
    ),
    (
        "[04] СИСТЕМА",
        "СИСТЕМА И ВЫВОД",
        "Режим GPU, лимит FPS, экраны и интеграция Windows.",
    ),
    (
        "[05] МОНИТОР",
        "ТЕЛЕМЕТРИЯ ПРОЦЕССА",
        "Живые показатели рендера, памяти и экранов.",
    ),
];
unsafe fn paint_main(s: &State, h: HWND, dc: HDC) {
    let mut cr = RECT::default();
    let _ = GetClientRect(h, &mut cr);
    let d = s.dpi.get();
    let p = |v| pos(v, d);
    let w = dp(cr.right, d);
    let h = dp(cr.bottom, d);
    let rail = super::rail(w);
    let a = accent(s.preset.get());
    let r = |x, y, w, h| rect(p(x), p(y), p(w), p(h));
    fill(dc, cr, BG);
    fill(dc, r(0, 0, rail, h), SIDE);
    fill(dc, r(rail - 1, 0, 1, h), LINE);
    let f = s.fonts.borrow();
    let l = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
    // ASCII console header badge
    let box_pad = 10;
    fill(dc, r(box_pad, 12, rail - box_pad * 2, 54), LINE);
    fill(dc, r(box_pad + 1, 13, rail - box_pad * 2 - 2, 52), BG);
    text_at(
        dc,
        r(box_pad + 8, 17, rail - box_pad * 2 - 16, 22),
        "VOID // EYE",
        f.bold,
        FG,
        l,
    );
    text_at(
        dc,
        r(box_pad + 8, 39, rail - box_pad * 2 - 16, 18),
        tr("КОНСОЛЬ v2"),
        f.mono,
        a,
        l,
    );
    text_at(
        dc,
        r(14, 78, rail - 28, 16),
        tr("-- МОДУЛИ --------"),
        f.mono,
        FAINT,
        l,
    );
    fill(dc, r(12, h - 54, rail - 24, 1), LINE);
    let live = if s.paused.get() {
        tr("[ ] ПАУЗА")
    } else {
        tr("[●] АКТИВНО")
    };
    text_at(
        dc,
        r(14, h - 42, rail - 28, 28),
        live,
        f.mono,
        if s.paused.get() { MUTED } else { a },
        l,
    );
    let page = s.page.get().min(NAV.len() - 1);
    let x = rail + 20;
    let width = w - x - 20;
    let active_name = s
        .selected
        .get()
        .map_or(tr("ПАКЕТ ГЛАЗА"), |d| d.name)
        .to_uppercase();
    let dirty_tag = if s.dirty.get() { "   [MOD *]" } else { "" };
    text_at(
        dc,
        r(x, 12, width, 18),
        &format!(
            "VE // {:02}  ::  {}{}",
            page + 1,
            active_name,
            dirty_tag
        ),
        f.mono,
        a,
        l,
    );
    text_at(dc, r(x, 30, width, 30), tr(NAV[page].1), f.title, FG, l);
    text_at(dc, r(x, 60, width, 20), tr(NAV[page].2), f.mono, MUTED, l);
    fill(dc, r(x, 86, width, 1), LINE);
    // Footer bar
    fill(dc, r(x, h - 54, width, 1), LINE);
    let status = s.status.borrow();
    let (badge, label, col) = if !status.is_empty() {
        ("[INFO]", status.as_str(), if s.dirty.get() { a } else { MUTED })
    } else if s.dirty.get() {
        ("[MOD*]", tr("Есть несохранённые правки (*)"), a)
    } else if page == CATALOG {
        if s.paused.get() {
            ("[HOLD]", tr("Выбор сохранён. Обои обновятся после паузы."), MUTED)
        } else {
            ("[ OK ]", tr("Смена образа применяется мгновенно."), MUTED)
        }
    } else {
        ("[ OK ]", tr("Состояние синхронизировано с рендерером."), MUTED)
    };
    let footer_w = if s.dirty.get() {
        (width - 252).max(0)
    } else {
        (width - 134).max(0)
    };
    text_at(dc, r(x, h - 46, 56, 34), badge, f.mono, col, l);
    text_at(dc, r(x + 56, h - 46, footer_w.saturating_sub(56), 34), label, f.normal, col, l);
}
// The preview is either real renderer pixels or an explicit unavailable state.
unsafe fn paint_preview(s: &State, d: &DRAWITEMSTRUCT) {
    let frame = s.preview.borrow();
    let fonts = s.fonts.borrow();
    let title = if s.page.get() == STUDIO {
        [
            tr("GPU-ПРЕВЬЮ  ::  [ АНФАС ]"),
            tr("GPU-ПРЕВЬЮ  ::  [ ПОВОРОТ ]"),
            tr("GPU-ПРЕВЬЮ  ::  [ ПОКОЙ ]"),
            tr("GPU-ПРЕВЬЮ  ::  [ СТРЕСС ]"),
        ][s.preview_pose.get().min(3)]
    } else {
        tr("GPU-ПРЕВЬЮ  ::  [ ШЕЙДЕР ]")
    };
    frame.paint(d.hDC, d.rcItem, &fonts, s.dpi.get(), title);
}
unsafe fn draw_btn(s: &State, d: &DRAWITEMSTRUCT) {
    if d.CtlID as i32 == PREVIEW {
        paint_preview(s, d);
        return;
    }
    if d.CtlType == ODT_COMBOBOX {
        let a = accent(s.preset.get());
        let dc = d.hDC;
        let r = d.rcItem;
        let focused = d.itemState.0 & ODS_SELECTED.0 != 0;
        fill(dc, r, if focused { mix(FIELD, a, 24) } else { FIELD });
        let idx = d.itemID as usize;
        let n = super::send(d.hwndItem, CB_GETLBTEXTLEN, idx, 0);
        let text = if (0..=8192).contains(&n) {
            let mut v = vec![0u16; n as usize + 1];
            let len = super::send(d.hwndItem, CB_GETLBTEXT, idx, v.as_mut_ptr() as isize);
            String::from_utf16_lossy(&v[..len.max(0).min(n) as usize])
        } else {
            String::from("—")
        };
        let mut q = r;
        q.left += pos(7, s.dpi.get());
        text_at(
            dc,
            q,
            &text,
            s.fonts.borrow().normal,
            if focused { a } else { FG },
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        if d.itemState.0 & ODS_FOCUS.0 != 0 {
            let _ = DrawFocusRect(dc, &r);
        }
        return;
    }
    let id = d.CtlID as i32;
    let dc = d.hDC;
    let r = d.rcItem;
    let dpi = s.dpi.get();
    let p = |v| pos(v, dpi);
    let a = accent(s.preset.get());
    if (CARD..CARD + Design::ALL.len() as i32).contains(&id) {
        let i = (id - CARD) as usize;
        let design = Design::ALL[i];
        let selected = s.selected.get() == Some(design);
        let edge = if selected {
            a
        } else if d.itemState.0 & ODS_FOCUS.0 != 0 {
            MUTED
        } else {
            LINE
        };
        fill(dc, r, edge);
        let inset = 1;
        let box_rect = rect(
            r.left + inset,
            r.top + inset,
            r.right - r.left - 2 * inset,
            r.bottom - r.top - 2 * inset,
        );
        fill(
            dc,
            box_rect,
            if selected { mix(CARD_BG, a, 14) } else { CARD_BG },
        );
        let mut canvas = box_rect;
        canvas.bottom -= p(28);
        fill(dc, canvas, 0x000000);
        let font = s.fonts.borrow();
        let style = DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS;
        match &s.cards.borrow()[i] {
            preview::Preview::Frame {
                width,
                height,
                bgra,
            } => {
                preview::blit(dc, canvas, *width, *height, bgra);
            }
            preview::Preview::Waiting => text_at(dc, canvas, "[ ... ]", font.mono, FAINT, style),
            preview::Preview::Unavailable => {
                text_at(dc, canvas, tr("[ НЕТ КАДРА ]"), font.mono, MUTED, style)
            }
        }
        fill(dc, rect(box_rect.left, canvas.bottom, box_rect.right - box_rect.left, 1), edge);
        let mut label = box_rect;
        label.top = canvas.bottom + 1;
        let name_str = if selected {
            format!("▸ {}", design.name.to_uppercase())
        } else {
            design.name.to_uppercase()
        };
        text_at(
            dc,
            label,
            &name_str,
            if selected { font.bold } else { font.mono },
            if selected { a } else { FG },
            style,
        );
        if selected {
            text_at(
                dc,
                rect(canvas.left + p(6), canvas.top + p(4), p(68), p(18)),
                "[ACTIVE]",
                font.mono,
                a,
                DT_SINGLELINE | DT_VCENTER,
            );
        }
        return;
    }
    let nav = (101..101 + NAV.len() as i32).contains(&id);
    let tab = (SECTION..SECTION + 4).contains(&id);
    let pose = (POSE..POSE + 4).contains(&id);
    let collapse = (COLLAPSE..COLLAPSE + 8).contains(&id);
    let active = (nav && id == 101 + s.page.get() as i32)
        || (tab && id == SECTION + s.studio_section.get() as i32)
        || (pose && id == POSE + s.preview_pose.get() as i32);
    let pressed = d.itemState.0 & 1 != 0;
    let border = if id == APPLY {
        a
    } else if active {
        a
    } else if collapse {
        LINE
    } else if nav {
        if active { a } else { SIDE }
    } else {
        LINE
    };
    let bg = if id == APPLY {
        if pressed {
            mix(a, 0x000000, 22)
        } else {
            a
        }
    } else if active {
        mix(SIDE, a, 16)
    } else if pressed {
        mix(FIELD, LINE, 50)
    } else if nav {
        SIDE
    } else if collapse {
        SIDE
    } else {
        FIELD
    };
    fill(dc, r, border);
    let inner = rect(
        r.left + 1,
        r.top + 1,
        (r.right - r.left - 2).max(1),
        (r.bottom - r.top - 2).max(1),
    );
    fill(dc, inner, bg);
    if active && !nav {
        fill(dc, rect(r.left, r.bottom - p(2), r.right - r.left, p(2)), a);
    } else if active && nav {
        fill(
            dc,
            rect(r.left, r.top + p(4), p(3), r.bottom - r.top - p(8)),
            a,
        );
    }
    let font = s.fonts.borrow();
    let text = super::get_text(d.hwndItem);
    let mut q = r;
    q.left += p(if nav || collapse { 10 } else { 4 });
    q.right -= p(4);
    let align = if nav || collapse { DT_LEFT } else { DT_CENTER };
    text_at(
        dc,
        q,
        &text,
        if active || id == APPLY {
            font.bold
        } else if collapse || pose || tab {
            font.mono
        } else {
            font.normal
        },
        if id == APPLY {
            0x090b0d
        } else if d.itemState.0 & ODS_DISABLED.0 != 0 {
            FAINT
        } else if active {
            a
        } else if collapse {
            MUTED
        } else if nav {
            MUTED
        } else {
            FG
        },
        align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
    if d.itemState.0 & ODS_FOCUS.0 != 0 {
        let mut q = r;
        q.left += p(2);
        q.top += p(2);
        q.right -= p(2);
        q.bottom -= p(2);
        let _ = DrawFocusRect(dc, &q);
    }
}
thread_local! {pub(super) static SETTINGS:Cell<HWND>=Cell::new(HWND::default());}
pub fn pretranslate(msg: &MSG) -> bool {
    if !(WM_KEYFIRST..=WM_KEYLAST).contains(&msg.message) {
        return false;
    }
    SETTINGS.with(|v| unsafe {
        let h = v.get();
        if h.is_invalid()
            || !IsWindowVisible(h).as_bool()
            || (msg.hwnd != h && !IsChild(h, msg.hwnd).as_bool())
            || !IsDialogMessageW(h, msg).as_bool()
        {
            return false;
        }
        let focus = windows::Win32::UI::Input::KeyboardAndMouse::GetFocus();
        if let Ok(body) = GetParent(focus) {
            if body != h && GetParent(body).ok() == Some(h) {
                let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const State;
                if !ptr.is_null() {
                    let s = &*ptr;
                    let mut r = RECT::default();
                    let mut cr = RECT::default();
                    let _ = GetWindowRect(focus, &mut r);
                    let mut pts = [
                        POINT {
                            x: r.left,
                            y: r.top,
                        },
                        POINT {
                            x: r.right,
                            y: r.bottom,
                        },
                    ];
                    let _ = MapWindowPoints(None, Some(body), &mut pts);
                    let _ = GetClientRect(body, &mut cr);
                    let delta = if pts[0].y < 0 {
                        pts[0].y
                    } else {
                        (pts[1].y - cr.bottom).max(0)
                    };
                    if delta != 0 {
                        let mut si = SCROLLINFO {
                            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                            fMask: SIF_POS,
                            ..Default::default()
                        };
                        let _ = GetScrollInfo(body, SB_VERT, &mut si);
                        s.push(Event::Scroll(si.nPos + dp(delta, s.dpi.get())));
                    }
                }
            }
        }
        true
    })
}

pub(super) unsafe extern "system" fn wnd(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCCREATE {
        let cs = &*(l.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(h, GWLP_USERDATA, cs.lpCreateParams as isize);
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const State;
    if ptr.is_null() {
        return DefWindowProcW(h, m, w, l);
    }
    let s = &*ptr;
    let main = s.main.get();
    let top = main == h;
    if m == s.taskbar && top {
        s.push(Event::RestoreTray);
        return LRESULT(0);
    }
    if m == s.showmsg && top {
        s.push(Event::Show);
        return LRESULT(0);
    }
    match m {
        WM_INPUT if top => s.clicks.borrow_mut().receive_filtered(l, main),
        WM_CLOSE if top => {
            let _ = ShowWindow(h, SW_HIDE);
            return LRESULT(0);
        }
        WM_SHOWWINDOW if top => {
            if w.0 != 0 {
                s.preview_needed.set(true);
            }
        }
        WM_SIZE if top => {
            let minimized = w.0 == SIZE_MINIMIZED as usize;
            if s.minimized.replace(minimized) && !minimized {
                s.preview_needed.set(true);
            }
            s.push(Event::Layout);
        }
        WM_DPICHANGED if top => {
            let r = &*(l.0 as *const RECT);
            let _ = SetWindowPos(
                h,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            s.push(Event::Dpi);
        }
        WM_GETMINMAXINFO if top => {
            let info = &mut *(l.0 as *mut MINMAXINFO);
            let d = GetDpiForWindow(h).max(96);
            info.ptMinTrackSize = POINT {
                x: pos(660, d),
                y: pos(480, d),
            };
        }
        WM_MEASUREITEM if l.0 != 0 => {
            let m = &mut *(l.0 as *mut MEASUREITEMSTRUCT);
            if m.CtlType == ODT_COMBOBOX {
                m.itemHeight = pos(23, s.dpi.get()) as u32;
                return LRESULT(1);
            }
        }
        WM_NOTIFY if l.0 != 0 => {
            let nh = &*(l.0 as *const NMHDR);
            if nh.code == NM_CUSTOMDRAW
                && (MOTION..MOTION + SLIDERS.len() as i32).contains(&(nh.idFrom as i32))
            {
                let cd = &*(l.0 as *const NMCUSTOMDRAW);
                if cd.dwDrawStage == CDDS_PREPAINT {
                    let d = s.dpi.get();
                    let p = |v| pos(v, d);
                    let mut r = RECT::default();
                    let _ = GetClientRect(nh.hwndFrom, &mut r);
                    let mut thumb = RECT::default();
                    super::send(
                        nh.hwndFrom,
                        TBM_GETTHUMBRECT,
                        0,
                        (&mut thumb as *mut RECT) as isize,
                    );
                    let dc = cd.hdc;
                    let cy = r.bottom / 2;
                    let bar_l = p(4);
                    let bar_w = (r.right - p(8)).max(1);
                    let cx = ((thumb.left + thumb.right) / 2).clamp(bar_l, bar_l + bar_w);
                    let a = accent(s.preset.get());
                    let bar_h = p(10);
                    let bar_top = cy - bar_h / 2;
                    fill(dc, r, BG);
                    // Terminal rectangular gauge bar: [██████░░░░]
                    fill(dc, rect(bar_l, bar_top, bar_w, bar_h), LINE);
                    fill(dc, rect(bar_l + 1, bar_top + 1, (bar_w - 2).max(1), (bar_h - 2).max(1)), SIDE);
                    let filled_w = (cx - bar_l - 1).max(0);
                    if filled_w > 0 {
                        fill(dc, rect(bar_l + 1, bar_top + 1, filled_w, (bar_h - 2).max(1)), mix(SIDE, a, 78));
                    }
                    // Crisp vertical cursor thumb
                    fill(dc, rect(cx - p(2), bar_top - p(3), p(4), bar_h + p(6)), a);
                    if windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == nh.hwndFrom {
                        let _ = DrawFocusRect(dc, &r);
                    }
                    return LRESULT(CDRF_SKIPDEFAULT as isize);
                }
            }
        }
        WM_DRAWITEM if l.0 != 0 => {
            draw_btn(s, &*(l.0 as *const DRAWITEMSTRUCT));
            return LRESULT(1);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            let dc = HDC(w.0 as _);
            let ctrl = HWND(l.0 as _);
            let id = GetDlgCtrlID(ctrl);
            let field = m == WM_CTLCOLOREDIT || m == WM_CTLCOLORLISTBOX;
            let in_pinned = !s.pinned.get().is_invalid() && GetParent(ctrl).ok() == Some(s.pinned.get());
            let c = if field {
                FIELD
            } else if in_pinned {
                SIDE
            } else {
                BG
            };
            SetTextColor(
                dc,
                rgb(if id >= 3000 || (VALUE..VALUE + 100).contains(&id) {
                    accent(s.preset.get())
                } else {
                    FG
                }),
            );
            SetBkColor(dc, rgb(c));
            SetBkMode(dc, OPAQUE);
            return LRESULT(if field {
                s.field.0 as isize
            } else if in_pinned {
                s.side.0 as isize
            } else {
                s.bg.0 as isize
            });
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            if top {
                paint_main(s, h, dc);
            } else if h == s.pinned.get() {
                let mut cr = RECT::default();
                let _ = GetClientRect(h, &mut cr);
                fill(dc, cr, SIDE);
                fill(dc, rect(0, (cr.bottom - 1).max(0), cr.right, 1), LINE);
            } else {
                fill(dc, ps.rcPaint, BG);
            };
            let _ = EndPaint(h, &ps);
            return LRESULT(0);
        }
        WM_PRINTCLIENT => {
            let dc = HDC(w.0 as _);
            if top {
                paint_main(s, h, dc);
            } else if h == s.pinned.get() {
                let mut cr = RECT::default();
                let _ = GetClientRect(h, &mut cr);
                fill(dc, cr, SIDE);
                fill(dc, rect(0, (cr.bottom - 1).max(0), cr.right, 1), LINE);
            } else {
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                fill(dc, r, BG);
            }
            return LRESULT(0);
        }
        WM_COMMAND => {
            let id = (w.0 & 65535) as i32;
            let code = ((w.0 >> 16) & 65535) as u16;
            if id == 2 && top && l.0 == 0 {
                let _ = ShowWindow(h, SW_HIDE);
            } else {
                s.push(Event::Cmd(id, code))
            };
            return LRESULT(0);
        }
        WM_HSCROLL if l.0 != 0 => {
            s.push(Event::Slide(GetDlgCtrlID(HWND(l.0 as _))));
            return LRESULT(0);
        }
        WM_VSCROLL if !top => {
            let mut info = SCROLLINFO {
                cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                fMask: SIF_ALL,
                ..Default::default()
            };
            let _ = GetScrollInfo(h, SB_VERT, &mut info);
            let value = match w.0 & 65535 {
                0 => info.nPos - 24,
                1 => info.nPos + 24,
                2 => info.nPos - info.nPage as i32,
                3 => info.nPos + info.nPage as i32,
                4 | 5 => info.nTrackPos,
                6 => 0,
                7 => info.nMax,
                _ => info.nPos,
            };
            s.push(Event::Scroll(value));
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((w.0 >> 16) as u16) as i16 as i32;
            s.push(Event::Scroll(if delta > 0 { -10001 } else { -10002 }));
            return LRESULT(0);
        }
        TRAY_MSG if top => {
            match (l.0 as u32) & 65535 {
                WM_LBUTTONUP | 0x400 | 0x401 => s.push(Event::Show),
                WM_CONTEXTMENU | WM_RBUTTONUP => s.push(Event::Tray),
                _ => {}
            }
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
