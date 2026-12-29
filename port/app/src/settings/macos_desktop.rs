//! Native settings-only menu bar integration. Login Item is explicit and optional.
use super::*;
use std::{
    collections::VecDeque,
    ffi::{c_char, c_int, c_void, CStr},
    ptr::NonNull,
};
extern "C" {
    fn ve_mac_session_tray_create(
        ctx: *mut c_void,
        callback: extern "C" fn(*mut c_void, c_int),
    ) -> *mut c_void;
    fn ve_mac_session_tray_sync(tray: *mut c_void, ru: bool, running: bool);
    fn ve_mac_session_tray_destroy(tray: *mut c_void);
    fn ve_mac_session_show();
    fn ve_mac_session_status() -> c_int;
    fn ve_mac_session_change(on: bool, error: *mut c_char, cap: usize) -> c_int;
    fn ve_mac_session_open_login_settings();
}
struct Events {
    ctx: egui::Context,
    queue: Mutex<VecDeque<c_int>>,
}
extern "C" fn queue(ctx: *mut c_void, action: c_int) {
    if ctx.is_null() || !(1..=4).contains(&action) {
        return;
    }
    // Context allocation is retained for the whole native item's lifetime;
    // callbacks and disposal are main-thread-only.
    let events = unsafe { &*(ctx.cast::<Events>()) };
    if let Ok(mut q) = events.queue.lock() {
        if q.len() < 64 {
            q.push_back(action);
        }
    }
    events.ctx.request_repaint();
}
struct Tray {
    native: NonNull<c_void>,
    events: Box<Events>,
    previous: Option<(bool, bool)>,
}
impl Tray {
    fn new(ctx: egui::Context) -> Option<Self> {
        let mut events = Box::new(Events {
            ctx,
            queue: Default::default(),
        });
        let native = NonNull::new(unsafe {
            ve_mac_session_tray_create((&mut *events as *mut Events).cast(), queue)
        })?;
        Some(Self {
            native,
            events,
            previous: None,
        })
    }
    fn sync(&mut self, ru: bool, running: bool) {
        if self.previous != Some((ru, running)) {
            unsafe { ve_mac_session_tray_sync(self.native.as_ptr(), ru, running) }
            self.previous = Some((ru, running));
        }
    }
    fn actions(&self) -> Vec<c_int> {
        self.events
            .queue
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        // Remove the native target first, then drop the callback's context.
        unsafe { ve_mac_session_tray_destroy(self.native.as_ptr()) }
    }
}
pub(super) struct Desktop {
    tray: Option<Tray>,
    attempted: bool,
    login_pending: bool,
    login_monitor: bool,
    service: Option<(c_int, Instant)>,
}
impl Desktop {
    pub fn new() -> Self {
        Self {
            tray: None,
            attempted: false,
            login_pending: false,
            login_monitor: false,
            service: None,
        }
    }
}
fn local(en: &'static str, ru: &'static str) -> &'static str {
    if i18n::is_russian() {
        ru
    } else {
        en
    }
}
impl Console {
    pub(super) fn mac_session_start(&mut self) {
        self.desktop_mac.login_pending = true;
    }
    pub(super) fn mac_tick(&mut self, ctx: &egui::Context) {
        if !self.desktop_mac.attempted {
            self.desktop_mac.attempted = true;
            self.desktop_mac.tray = Tray::new(ctx.clone());
        }
        let login = std::mem::take(&mut self.desktop_mac.login_pending);
        let mut start = login;
        let mut stop = false;
        if let Some(t) = &self.desktop_mac.tray {
            for event in t.actions() {
                match event {
                    1 => {
                        unsafe { ve_mac_session_show() }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    2 => {
                        start = true;
                        stop = false;
                    }
                    3 => {
                        stop = true;
                        start = false;
                        self.desktop_mac.login_monitor = false;
                    }
                    4 => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        return;
                    }
                    _ => {}
                }
            }
        }
        if stop {
            if let Err(e) = self.wall.stop() {
                self.notice = Some(e.to_string());
            }
        }
        if start && !self.wall.running() && self.persist() {
            if let Err(e) = self.wall.start("--wallpaper", &self.dir) {
                self.notice = Some(e);
            } else if login && self.desktop_mac.tray.is_some() {
                // Keep fallback visible if no native tray exists, or reopen
                // without requesting focus if the guarded wallpaper fails.
                self.desktop_mac.login_monitor = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
        }
        if self.desktop_mac.login_monitor && !self.wall.running() {
            self.desktop_mac.login_monitor = false;
            if self.notice.is_some() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            }
        }
        if let Some(t) = &mut self.desktop_mac.tray {
            t.sync(i18n::is_russian(), self.wall.running());
        }
    }
    pub(super) fn mac_session_panel(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.heading(local("macOS session", "Сеанс macOS"));
        if self.desktop_mac.tray.is_some() {
            if ui
                .button(local(
                    "Minimize settings (menu bar stays active)",
                    "Свернуть настройки (значок останется в строке меню)",
                ))
                .clicked()
            {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
        } else {
            ui.small(local(
                "Menu bar item unavailable. The console remains usable.",
                "Значок недоступен. Настройки и управление обоями продолжают работать.",
            ));
        }
        let default_path = voideye_core::config::try_default_config_dir().ok();
        if default_path.as_ref() != std::path::absolute(&self.dir).ok().as_ref() {
            ui.small(local(
                "Login start only uses the default VoidEye configuration directory.",
                "Автозапуск использует только стандартную папку настроек VoidEye.",
            ));
            return;
        }
        let now = Instant::now();
        if self
            .desktop_mac
            .service
            .is_none_or(|(_, last)| now.saturating_duration_since(last) >= Duration::from_secs(2))
        {
            self.desktop_mac.service = Some((unsafe { ve_mac_session_status() }, now));
        }
        let status = self.desktop_mac.service.map(|(s, _)| s).unwrap_or(-1);
        let mut on = status == 1 || status == 2;
        if ui
            .add_enabled(
                status >= 0,
                egui::Checkbox::new(
                    &mut on,
                    local("Start wallpaper at login", "Запускать обои при входе"),
                ),
            )
            .changed()
        {
            let mut err = [0 as c_char; 512];
            if unsafe { ve_mac_session_change(on, err.as_mut_ptr(), err.len()) } != 0 {
                self.notice = Some(
                    unsafe { CStr::from_ptr(err.as_ptr()) }
                        .to_string_lossy()
                        .into_owned(),
                );
            }
            self.desktop_mac.service = None;
        }
        if status == 2 {
            ui.small(local(
                "Awaiting approval in System Settings.",
                "Требуется разрешение в системных настройках.",
            ));
            if ui
                .button(local(
                    "Open Login Items settings",
                    "Открыть настройки объектов входа",
                ))
                .clicked()
            {
                unsafe { ve_mac_session_open_login_settings() }
            }
        } else if status < 0 {
            ui.small(local(
                "Login Items require a complete VoidEye.app on macOS 13 or later.",
                "Для автозапуска нужен полный VoidEye.app и macOS 13 или новее.",
            ));
        }
        ui.ctx().request_repaint_after(Duration::from_secs(2));
    }
}
