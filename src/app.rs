//! Startup and ordering of one service iteration. Platform work is grouped by concern.
#[path = "app/commands.rs"]
mod commands;
#[path = "app/packs.rs"]
mod packs;
#[path = "app/preview.rs"]
mod preview;
#[path = "app/surfaces.rs"]
mod surfaces;
#[path = "app/timing.rs"]
mod timing;

#[cfg(test)]
#[path = "app/tests.rs"]
mod tests;

use self::{
    packs::{scan_packs, ActivePack},
    preview::SettingsPreview,
    surfaces::{render_layers, Layer, SurfaceRecovery},
};
use crate::{
    config::{self, Store},
    contracts::{i18n, Config, DesktopEvent, MonitorInfo},
    desktop::{self, Desktop},
    eye_packs::Packs,
    input::Cursor,
    performance::PerformanceController,
    renderer::Gpu,
    ui::Ui,
    Mode, Options,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::w;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    PostMessageW, RegisterWindowMessageW, HWND_BROADCAST,
};

struct Instance(HANDLE);
impl Instance {
    fn take() -> Result<Option<Self>, String> {
        unsafe {
            let h = CreateMutexW(None, false, w!("Local\\VoidEye.Desktop.v1"))
                .map_err(|e| e.to_string())?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(h);
                let m = RegisterWindowMessageW(w!("VoidEye.ShowSettings.1"));
                if m != 0 {
                    let _ = PostMessageW(Some(HWND_BROADCAST), m, WPARAM(0), LPARAM(0));
                }
                Ok(None)
            } else {
                Ok(Some(Self(h)))
            }
        }
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Runtime {
    // Drop targets and their device before the owning windows, including on an error path.
    settings_preview: SettingsPreview,
    layers: Vec<Layer>,
    gpu: Option<Gpu>,
    ui: Ui,
    desktop: Desktop,
    config: Config,
    store: Store,
    packs: Packs,
    active_pack: ActivePack,
    monitors: Vec<MonitorInfo>,
    names: Vec<String>,
    paused: bool,
    performance: PerformanceController,
    surfaces: SurfaceRecovery,
    save_at: Option<Instant>,
    preview: bool,
    exe: PathBuf,
    salt: u64,
}

pub fn run(o: &Options) -> Result<(), String> {
    let preview = o.mode == Mode::Preview;
    // A diagnostic/preview session is independent and must not wake a live wallpaper.
    let _instance = if preview {
        None
    } else {
        let Some(i) = Instance::take()? else {
            return Ok(());
        };
        Some(i)
    };
    desktop::init_dpi();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = o.config_dir.clone().unwrap_or_else(|| {
        exe.parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf()
    });
    let packs = Packs::new(dir.clone());
    let mut storage = Store::open(dir);
    let mut c = storage.config();
    i18n::set(c.language);
    c.autostart = if preview {
        false
    } else {
        config::autostart_enabled(&exe)
    };
    let monitors = desktop::enumerate_monitors()?;
    let d = Desktop::new()?;
    let mut ui = Ui::new(&c, &monitors)?;
    let paused = o.paused;
    let names = storage.names();
    ui.sync(&c, &monitors, paused, &names);
    scan_packs(&packs, &mut ui, false);
    if !preview && !o.silent {
        ui.show_settings();
    }
    if let Some(msg) = storage.warning.take() {
        ui.notify(&msg);
    }
    let start = Instant::now();
    let until = o.duration.and_then(|d| start.checked_add(d));
    let salt = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let performance = PerformanceController::new();
    let mut gpu = None;
    let mut dirty: Option<Instant> = None;
    let mut active_pack = ActivePack {
        id: None,
        source: None,
        material_abi: 2,
    };
    if c.eye_pack.is_some() {
        let requested = c.clone();
        active_pack.select(&packs, &mut c.eye_pack, &mut gpu, |msg| ui.notify(msg));
        if requested.eye_pack != c.eye_pack {
            c = storage.switch(&requested, requested.preset, c.eye_pack.clone());
            dirty = Some(start);
            ui.sync(&c, &monitors, paused, &names);
        }
    }
    ui.set_active_material_abi(active_pack.id.as_deref(), active_pack.material_abi);
    // Optional bounded, local live QA. Only explicit edits, never cursor or click data.
    let report = o.report.as_deref().filter(|_| until.is_some());
    let mut runtime = Runtime {
        settings_preview: SettingsPreview::default(),
        layers: Vec::new(),
        gpu,
        ui,
        desktop: d,
        config: c,
        store: storage,
        packs,
        active_pack,
        monitors,
        names,
        paused,
        performance,
        surfaces: SurfaceRecovery::new(start),
        save_at: dirty,
        preview,
        exe,
        salt,
    };
    runtime.serve(start, until, report)
}

impl Runtime {
    fn serve(
        &mut self,
        start: Instant,
        until: Option<Instant>,
        report: Option<&Path>,
    ) -> Result<(), String> {
        let mut cursor = Cursor::new(start);
        let mut stats_at = start + Duration::from_secs(1);
        let mut suspended = false;
        let mut locked = false;
        let mut monitor_off = false;
        let mut presentations = Vec::new();
        'service: loop {
            let now = Instant::now();
            if until.is_some_and(|t| now >= t) {
                break;
            }
            for e in self.desktop.pump() {
                self.performance.handle_event(&e);
                match e {
                    DesktopEvent::Quit => break 'service,
                    DesktopEvent::DisplayChanged | DesktopEvent::ShellRestarted => {
                        self.surfaces.rebuild_at = Some(now + Duration::from_millis(170));
                    }
                    DesktopEvent::PowerResume => {
                        suspended = false;
                        self.surfaces.rebuild_at = Some(now + Duration::from_millis(350));
                    }
                    DesktopEvent::PowerSuspend => suspended = true,
                    DesktopEvent::SessionLock(v) => locked = v,
                    DesktopEvent::MonitorPower(on) => monitor_off = !on,
                }
            }
            if self.dispatch_commands(now).is_break() {
                break;
            }
            if self.save_at.is_some_and(|t| now >= t) {
                if let Err(e) = self.store.save(&self.config) {
                    self.ui.notify(&e)
                }
                self.save_at = None;
            }
            let inactive = suspended || locked || monitor_off;
            self.recover_surfaces(now, inactive);
            let block = self.paused || inactive || self.surfaces.rebuild_at.is_some();
            self.performance.poll(now, self.preview, block);
            let observing = !block && self.performance.needs_input(&self.config);
            let gaming = self.performance.gaming(&self.config);
            let click = self
                .ui
                .click_sample(observing && !gaming, &self.config)
                .unwrap_or_else(|e| {
                    self.ui.notify(&e);
                    (false, 0., crate::input::ClickPulse::default())
                });
            // Suppress stale motion and input while every output is paused.
            let mouse = if observing {
                Some(cursor.poll(now, click))
            } else {
                cursor = Cursor::new(now);
                None
            };

            let device_failure = render_layers(
                &mut self.layers,
                self.desktop.surfaces(),
                &mut self.performance,
                self.gpu.as_ref(),
                now,
                &self.config,
                self.active_pack.material_abi,
                mouse,
                block,
                &self.ui,
                report.is_some(),
                &mut presentations,
            )
            .err();
            if let Some(e) = device_failure {
                self.device_failed(now, e);
            }
            let allow_ui = !self.paused && !inactive && !gaming;
            self.update_previews(allow_ui);
            if now >= stats_at {
                self.ui.set_stats(self.performance.snapshot(now));
                stats_at = now + Duration::from_secs(1);
            }
            self.wait_for_work(Instant::now(), stats_at, until, inactive, allow_ui);
        }
        if self.save_at.is_some() {
            self.store.save(&self.config)?;
        }
        self.layers.clear();
        drop(self.gpu.take());
        if let Some(path) = report {
            let bytes = serde_json::to_vec_pretty(&presentations).map_err(|e| e.to_string())?;
            config::atomic_write(path, &bytes).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
