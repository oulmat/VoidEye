use crate::contracts::i18n::{self, lfmt, tr};
use crate::{
    animation::{look_for, seed, settings_frame_for, Animation},
    config::{self, Store},
    contracts::{Config, Design, DesktopEvent, MonitorInfo, PreviewPose, UiCommand},
    desktop::{self, Desktop},
    eye_packs::Packs,
    input::Cursor,
    performance::PerformanceController,
    renderer::{Gpu, Target},
    ui::Ui,
    Mode, Options,
};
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
struct Layer {
    monitor: MonitorInfo,
    target: Target,
    anim: Animation,
    last: Option<Instant>,
    edited: Option<Instant>,
}
fn selected(monitors: &[MonitorInfo], c: &Config, preview: bool) -> Vec<MonitorInfo> {
    let mut list = monitors
        .iter()
        .filter(|m| c.monitors.is_empty() || c.monitors.contains(&m.id))
        .cloned()
        .collect::<Vec<_>>();
    if preview && list.len() > 1 {
        let index = list.iter().position(|m| m.primary).unwrap_or(0);
        let one = list.swap_remove(index);
        list.clear();
        list.push(one);
    }
    list
}
fn init_layers(
    d: &mut Desktop,
    g: &mut Option<Gpu>,
    layers: &mut Vec<Layer>,
    monitors: &[MonitorInfo],
    c: &Config,
    preview: bool,
    salt: u64,
    active: &ActivePack,
) -> Result<(), String> {
    // Release every RTV/back buffer before destroying/reparenting its HWND. Never fall
    // back to a visible top-level wallpaper window if WorkerW is unavailable.
    layers.clear();
    let chosen = selected(monitors, c, preview);
    d.sync(&chosen, preview)?;
    if chosen.is_empty() {
        return Ok(());
    }
    if g.is_none() {
        *g = Some(active.restore()?);
    }
    let gpu = g.as_ref().unwrap();
    // Build atomically: a failed target does not leave a half-usable rendering set.
    let mut new_layers = Vec::with_capacity(d.surfaces().len());
    for s in d.surfaces() {
        let m = &s.monitor;
        new_layers.push(Layer {
            target: gpu.target(s.hwnd, m.width, m.height)?,
            anim: Animation::new(seed(&m.id) ^ salt),
            monitor: m.clone(),
            last: None,
            edited: None,
        });
    }
    *layers = new_layers;
    Ok(())
}
// Compile first, without releasing old DXGI targets. A failed import never replaces a
// functioning shader with uncompiled bytes. Recovery uses the in-memory accepted source.
struct ActivePack {
    id: Option<String>,
    source: Option<Vec<u8>>,
    material_abi: u32,
}
impl ActivePack {
    fn restore(&self) -> Result<Gpu, String> {
        if let Some(src) = self.source.as_deref() {
            return Gpu::from_hlsl(src, false);
        }
        let mut g = Gpu::new()?;
        if let Some(d) = self.id.as_deref().and_then(Design::from_id) {
            g.select(Some(d), None)?;
        }
        Ok(g)
    }
    fn select(
        &mut self,
        packs: &Packs,
        desired: &mut Option<String>,
        gpu: &mut Option<Gpu>,
        mut notify: impl FnMut(&str),
    ) -> bool {
        let design = desired
            .as_deref()
            .map_or(Some(Design::ALL[0]), Design::from_id);
        let mut load = || -> Result<(Option<Vec<u8>>, u32), String> {
            let (local, abi) = match (design, desired.as_deref()) {
                (None, Some(id)) => {
                    let (source, abi) = packs.source_with_abi(id)?;
                    (Some(source), abi)
                }
                _ => (None, 2),
            };
            if gpu.is_none() {
                *gpu = Some(Gpu::new()?);
            }
            gpu.as_mut().unwrap().select(design, local.as_deref())?;
            Ok((local, abi))
        };
        match load() {
            Ok((source, abi)) => {
                self.id = desired.clone();
                self.source = source;
                self.material_abi = abi;
                true
            }
            Err(e) => {
                *desired = self.id.clone();
                notify(&lfmt!("Look could not load. The previous selection was kept. {}", "Образ не загружен. Сохранён предыдущий выбор. {}",
                    e.chars().take(400).collect::<String>()
                ));
                false
            }
        }
    }
}
// The settings thumbnail is one snapshot of exactly the loaded shader, not a second
// continuously animated wallpaper. No GPU work if the appearance page is hidden.
const PREVIEW_SIZE: (u32, u32) = (512, 288);
const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(180);
#[derive(Default)]
struct SettingsPreview {
    pending: Option<(Instant, Config, PreviewPose)>,
    temporary: Option<Gpu>,
    temporary_attempted: bool,
}
impl SettingsPreview {
    fn queue(&mut self, c: Config, pose: PreviewPose, now: Instant) {
        self.pending = Some((now + PREVIEW_DEBOUNCE, c, pose));
    }
    fn deadline(&self) -> Option<Instant> {
        self.pending.as_ref().map(|(due, _, _)| *due)
    }
    fn take_if_due(&mut self, now: Instant) -> Option<(Config, PreviewPose)> {
        if self.deadline().is_some_and(|due| now >= due) {
            self.pending.take().map(|(_, c, pose)| (c, pose))
        } else {
            None
        }
    }
    fn release_temporary(&mut self) {
        self.temporary = None;
        self.temporary_attempted = false;
    }
    fn clear(&mut self) {
        self.pending = None;
        self.release_temporary();
    }
    fn render(
        &mut self,
        c: &Config,
        pose: PreviewPose,
        active: &ActivePack,
        gpu: Option<&Gpu>,
    ) -> Result<Vec<u8>, String> {
        if c.eye_pack != active.id {
            return Err("Select and apply the eye pack first".into());
        }
        let renderer = if let Some(g) = gpu {
            self.release_temporary();
            g
        } else {
            if !self.temporary_attempted {
                self.temporary_attempted = true;
                // WorkerW can be unavailable or no outputs selected. Use only a temporary
                // hardware renderer and accepted in-memory source; never read/compile an
                // unselected pack on every slider movement.
                self.temporary = Some(active.restore()?);
            }
            self.temporary
                .as_ref()
                .ok_or("Hardware preview unavailable")?
        };
        let (frame, look) =
            settings_frame_for(c, pose, PREVIEW_SIZE.0, PREVIEW_SIZE.1, active.material_abi);
        let pixels = renderer.offscreen_rgba_with_look(&frame, &look)?;
        if pixels.len() != PREVIEW_SIZE.0 as usize * PREVIEW_SIZE.1 as usize * 4 {
            return Err("Incomplete preview frame".into());
        }
        Ok(pixels)
    }
}
#[cfg(test)]
fn settings_frame(
    config: &Config,
    pose: PreviewPose,
) -> (crate::contracts::FrameUniforms, Animation) {
    crate::animation::pose_frame(config, pose, PREVIEW_SIZE.0, PREVIEW_SIZE.1)
}
fn scan_packs(packs: &Packs, ui: &mut Ui, feedback: bool) {
    match packs.list() {
        Ok((list, invalid)) => {
            ui.set_eye_packs(&list);
            if feedback {
                ui.notify(&lfmt!("Found {} packs. Skipped {invalid} invalid packs.", "Найдено наборов: {}. Некорректных пропущено: {invalid}.",
                    list.len()
                ))
            }
        }
        Err(e) => {
            ui.set_eye_packs(&[]);
            ui.notify(&lfmt!("The eyes folder is unavailable: {e}", "Папка eyes недоступна: {e}"))
        }
    }
}
fn remember_surface_error(ui: &mut Ui, msg: String, prev: &mut String) {
    if msg != *prev {
        ui.notify(&lfmt!("Rendering paused. {msg} Retrying automatically.", "Рендеринг приостановлен. {msg} Повторная попытка будет выполнена автоматически."
        ));
        *prev = msg;
    }
}
fn ms_until(deadline: Instant, now: Instant) -> u32 {
    let d = deadline.saturating_duration_since(now);
    d.as_millis()
        .saturating_add(u128::from(d.subsec_nanos() % 1_000_000 != 0))
        .min(u32::MAX as u128) as u32
}
fn render_layers(
    layers: &mut [Layer],
    perf: &mut PerformanceController,
    gpu: Option<&Gpu>,
    now: Instant,
    c: &Config,
    material_abi: u32,
    mouse: Option<crate::input::Sample>,
    block: bool,
    ui: &Ui,
    report: bool,
    presentations: &mut Vec<serde_json::Value>,
) -> Result<(), String> {
    let idle = mouse.map(|s| s.idle).unwrap_or(Duration::ZERO);
    // Nothing should suddenly rage on a second monitor while another one
    // has a game in foreground and raw mouse observation is suspended.
    let allow_idle_anger = !perf.gaming(c);

    for l in layers {
        let plan = perf.frame_plan(&l.monitor, now, c, idle, block);
        if plan.fps == 0 || block {
            l.last = None;
            l.anim.suspend_idle_anger();
            continue;
        }
        if plan.draw {
            l.anim.set_idle_anger_allowed(allow_idle_anger);
            let mouse = mouse.unwrap_or(crate::input::Sample {
                xy: [0, 0],
                speed: 0.,
                idle: Duration::ZERO,
                known: false,
                stress: 0.,
            });
            let begin = Instant::now();
            let dt = l
                .last
                .map(|t| now.saturating_duration_since(t).as_secs_f32())
                .unwrap_or(0.);
            let frame = l.anim.frame(&l.monitor, c, mouse, dt, plan.quality);
            let look = look_for(c, material_abi, Some(&l.anim));
            let gpu_ref = gpu.ok_or("Missing device")?;
            gpu_ref.set_particles(l.anim.particles_uniform());
            match gpu_ref.submit_with_look(&mut l.target, &frame, &look) {
                Ok(hr) if hr == windows::Win32::Graphics::Dxgi::DXGI_ERROR_WAS_STILL_DRAWING => {
                    if l.edited.is_some_and(|t| {
                        now.saturating_duration_since(t) < Duration::from_millis(200)
                    }) {
                        perf.retry_present(&l.monitor, now);
                    }
                }
                Ok(hr) => {
                    if let Some(at) = l.edited.take() {
                        if report && presentations.len() < 512 {
                            presentations.push(serde_json::json!({
                                "monitor":l.monitor.id,"design":Design::selected(c).map(|d|d.name),
                                "settings_foreground":ui.foreground(),"present_hresult":hr.0,
                                "event_loop_to_present_us":at.elapsed().as_micros()
                            }));
                        }
                    }
                }
                Err(e) => return Err(e),
            }
            l.last = Some(now);
            perf.record_frame(begin.elapsed());
        }
    }
    Ok(())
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
    let mut monitors = desktop::enumerate_monitors()?;
    let mut d = Desktop::new()?;
    let mut ui = Ui::new(&c, &monitors)?;
    let mut paused = o.paused;
    let mut names = storage.names();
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
    let mut cursor = Cursor::new(start);
    let mut perf = PerformanceController::new();
    let mut layers: Vec<Layer> = vec![];
    let mut gpu = None;
    let mut reinit = Some(start);
    let mut retry = Duration::from_secs(1);
    let mut last_error = String::new();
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
    let mut healthy_at = start + Duration::from_secs(2);
    let mut stats_at = start + Duration::from_secs(1);
    let mut suspended = false;
    let mut locked = false;
    let mut monitor_off = false;
    let mut settings_preview = SettingsPreview::default();
    // Optional bounded, local live QA. Only explicit edits, never cursor or click data.
    let report = o.report.as_deref().filter(|_| until.is_some());
    let mut presentations = Vec::new();
    'service: loop {
        let now = Instant::now();
        if until.is_some_and(|t| now >= t) {
            break;
        }
        for e in d.pump() {
            perf.handle_event(&e);
            match e {
                DesktopEvent::Quit => break 'service,
                DesktopEvent::DisplayChanged | DesktopEvent::ShellRestarted => {
                    reinit = Some(now + Duration::from_millis(170));
                }
                DesktopEvent::PowerResume => {
                    suspended = false;
                    reinit = Some(now + Duration::from_millis(350));
                }
                DesktopEvent::PowerSuspend => suspended = true,
                DesktopEvent::SessionLock(v) => locked = v,
                DesktopEvent::MonitorPower(on) => monitor_off = !on,
            }
        }
        let mut sync_ui = false;
        for cmd in ui.take_commands() {
            let old = c.clone();
            let mut reload_pack = false;
            let mut refresh = false;
            match cmd {
                UiCommand::SetLanguage(language) => {
                    if c.language != language {
                        c.language = language;
                        sync_ui = true;
                        // Locale is presentation only; no GPU refresh, input reset or look change.
                        dirty = Some(now + Duration::from_millis(450));
                    }
                    continue;
                }
                UiCommand::SelectEyePack(id) => {
                    c = storage.switch(&c, c.preset, id);
                    reload_pack = old.eye_pack != c.eye_pack;
                }
                UiCommand::ReloadEyePacks => {
                    scan_packs(&packs, &mut ui, true);
                    reload_pack = c.eye_pack.is_some() && Design::selected(&c).is_none();
                }
                UiCommand::OpenEyeFolder => {
                    if let Err(e) = packs.open_folder() {
                        ui.notify(&e)
                    }
                }
                UiCommand::Exit => break 'service,
                UiCommand::PauseToggle => {
                    paused = !paused;
                    sync_ui = true;
                }
                UiCommand::ShowSettings => ui.show_settings(),
                UiCommand::ShowPerformance => ui.show_performance(),
                UiCommand::ToggleGaming => c.gaming_mode = !c.gaming_mode,
                UiCommand::SelectDesign(p) => {
                    c = storage.switch(&c, p.preset, p.id.map(str::to_owned));
                    refresh = true;
                }
                UiCommand::ResetMaterial => {
                    c.material = Default::default();
                }
                UiCommand::ResetCurrentLook => {
                    config::reset_look(&mut c);
                    // An already-default saved look can still have an edited local draft.
                    // Acknowledge the reset and refresh even when no persisted value changed.
                    sync_ui = true;
                    refresh = true;
                }
                UiCommand::CopyMaterialTo(key) => {
                    if active_pack.material_abi < 2 {
                        ui.notify(tr("Этот набор поддерживает только авторский материал."));
                        continue;
                    }
                    let supported = key
                        .strip_prefix("pack:")
                        .map_or(true, |id| packs.material_abi(id).is_ok_and(|abi| abi >= 2));
                    if !supported {
                        ui.notify(tr("Целевой набор не поддерживает настройку структуры."));
                        continue;
                    }
                    match storage.copy_material_to(&key, &c) {
                        Ok(()) => {
                            if let Some(i) = Design::ALL.iter().position(|d| {
                                let mut defaults = Config::default();
                                config::design(&mut defaults, *d);
                                defaults.design_key() == key
                            }) {
                                ui.invalidate_card(i);
                            }
                            dirty = Some(now + Duration::from_millis(450));
                            ui.notify(tr("Структура скопирована."));
                        }
                        Err(e) => ui.notify(&e),
                    }
                }
                UiCommand::Reset => {
                    let old_language = c.language;
                    let old_autostart = c.autostart;
                    c = Config::default();
                    c.language = old_language;
                    c.autostart = old_autostart;
                }
                UiCommand::SavePreset(s) => match storage.save_preset(&s, &c) {
                    Ok(()) => {
                        names = storage.names();
                        ui.notify(tr("Пресет сохранён."));
                        sync_ui = true;
                    }
                    Err(e) => ui.notify(&e),
                },
                UiCommand::LoadPreset(s) => match storage.load_preset(&s, &c) {
                    Ok(p) => c = p,
                    Err(e) => ui.notify(&e),
                },
                UiCommand::Apply(mut next) => {
                    next.language = c.language;
                    config::validate(&mut next);
                    if next.autostart != c.autostart {
                        if preview {
                            next.autostart = c.autostart;
                            ui.notify(tr("Автозапуск доступен только в режиме обоев."));
                        } else if let Err(e) = config::set_autostart(&exe, next.autostart) {
                            next.autostart = c.autostart;
                            ui.notify(&lfmt!("Could not change startup: {e}", "Не удалось изменить автозапуск: {e}"))
                        }
                        sync_ui = true;
                    }
                    c = next;
                }
            }
            if reload_pack || old.eye_pack != c.eye_pack {
                if active_pack.select(&packs, &mut c.eye_pack, &mut gpu, |msg| ui.notify(msg)) {
                    ui.set_active_material_abi(active_pack.id.as_deref(), active_pack.material_abi);
                    settings_preview.clear();
                    refresh = true;
                } else {
                    c = old;
                    ui.restore_selection();
                    continue;
                }
                sync_ui = true;
            }
            if old.design_key() != c.design_key() {
                // Switching designs immediately resets accumulated click/spin/particle/anger state
                // without interrupting smooth cursor tracking or user settings.
                ui.reset_clicks();
                for layer in &mut layers {
                    layer.anim.reset_transient_effects();
                }
            }
            if refresh || old != c {
                perf.request_refresh();
                for layer in &mut layers {
                    layer.edited = Some(now);
                }
                if ui.preview_visible() {
                    ui.request_preview();
                }
            }
            if old != c {
                storage.remember(&old);
                if storage.remember(&c) {
                    if let Some(i) = Design::ALL
                        .iter()
                        .position(|d| Design::selected(&c) == Some(*d))
                    {
                        ui.invalidate_card(i);
                    }
                }
                if old.monitors != c.monitors {
                    reinit = Some(now);
                }
                dirty = Some(now + Duration::from_millis(450));
                sync_ui = true;
            }
        }
        if sync_ui {
            ui.sync(&c, &monitors, paused, &names);
        }
        if dirty.is_some_and(|t| now >= t) {
            if let Err(e) = storage.save(&c) {
                ui.notify(&e)
            }
            dirty = None;
        }
        let inactive = suspended || locked || monitor_off;
        if !inactive && now >= healthy_at {
            if reinit.is_none() && !layers.is_empty() && !d.healthy() {
                reinit = Some(now);
            }
            healthy_at = now + Duration::from_secs(2);
        }
        if !inactive && reinit.is_some_and(|t| now >= t) {
            // Re-enumerate on actual topology change/recovery, not on every frame.
            let reset = desktop::enumerate_monitors().and_then(|list| {
                monitors = list;
                ui.sync(&c, &monitors, paused, &names);
                init_layers(
                    &mut d,
                    &mut gpu,
                    &mut layers,
                    &monitors,
                    &c,
                    preview,
                    salt,
                    &active_pack,
                )
            });
            match reset {
                Ok(()) => {
                    let selected = layers.iter().map(|l| l.monitor.clone()).collect::<Vec<_>>();
                    perf.sync_monitors(&selected);
                    reinit = None;
                    retry = Duration::from_secs(1);
                    last_error.clear();
                }
                Err(e) => {
                    layers.clear();
                    gpu = None;
                    let _ = d.sync(&[], preview); // Remove stale windows so original wallpaper is immediately visible.
                    perf.sync_monitors(&[]);
                    remember_surface_error(&mut ui, e, &mut last_error);
                    reinit = Some(now + retry);
                    retry = (retry * 2).min(Duration::from_secs(10));
                }
            }
        }
        let block = paused || inactive || reinit.is_some();
        perf.poll(now, preview, block);
        let observing = !block && perf.needs_input(&c);
        let gaming = perf.gaming(&c);
        let click = ui
            .click_sample(observing && !gaming, &c)
            .unwrap_or_else(|e| {
                ui.notify(&e);
                (false, 0.)
            });
        // Suppress stale motion and input while every output is paused.
        let mouse = if observing {
            Some(cursor.poll(now, click))
        } else {
            cursor = Cursor::new(now);
            None
        };

        let device_failure = render_layers(
            &mut layers,
            &mut perf,
            gpu.as_ref(),
            now,
            &c,
            active_pack.material_abi,
            mouse,
            block,
            &ui,
            report.is_some(),
            &mut presentations,
        )
        .err();
        if let Some(e) = device_failure {
            layers.clear();
            gpu = None;
            let _ = d.sync(&[], preview);
            perf.sync_monitors(&[]);
            remember_surface_error(&mut ui, e, &mut last_error);
            reinit = Some(now + retry);
            retry = (retry * 2).min(Duration::from_secs(10));
        }
        let allow_ui = !paused && !inactive && !gaming;
        if allow_ui && ui.catalog_visible() {
            if let Some(i) = ui.next_card() {
                let d = Design::ALL[i];
                let card = storage.card_config(&c, d);
                let f = crate::animation::card_frame_for(&card);
                let look = look_for(&card, 2, None);
                let image = match gpu.as_mut() {
                    Some(g) => g.thumbnail_with_look(d, &f, &look),
                    None => active_pack.restore().and_then(|mut g| {
                        let v = g.thumbnail_with_look(d, &f, &look);
                        gpu = Some(g);
                        v
                    }),
                };
                ui.cache_card(i, image.unwrap_or_default());
            }
        }
        if !ui.preview_visible() {
            settings_preview.clear();
        } else if !allow_ui {
            settings_preview.release_temporary();
        } else {
            if gpu.is_some() && settings_preview.temporary_attempted {
                settings_preview.release_temporary();
            }
            let preview_now = Instant::now();
            if let Some((draft, pose)) = ui.take_preview_request() {
                settings_preview.queue(draft, pose, preview_now);
            }
            if let Some((draft, pose)) = settings_preview.take_if_due(preview_now) {
                match settings_preview.render(&draft, pose, &active_pack, gpu.as_ref()) {
                    Ok(bytes) => ui.set_preview_rgba(PREVIEW_SIZE.0, PREVIEW_SIZE.1, bytes),
                    Err(_) => ui.set_preview_rgba(0, 0, Vec::new()),
                }
            }
        }
        if now >= stats_at {
            ui.set_stats(perf.snapshot(now));
            stats_at = now + Duration::from_secs(1);
        }
        let now = Instant::now();
        let mut timeout = perf.next_wait_ms(now).min(ms_until(stats_at, now));
        if !inactive {
            timeout = timeout.min(ms_until(healthy_at, now));
            if allow_ui {
                if ui.catalog_visible() && ui.next_card().is_some() {
                    timeout = timeout.min(8);
                }
                if let Some(t) = settings_preview.deadline() {
                    timeout = timeout.min(ms_until(t, now));
                }
            }
            if let Some(t) = reinit {
                timeout = timeout.min(ms_until(t, now));
            }
        }
        if let Some(t) = dirty {
            timeout = timeout.min(ms_until(t, now));
        }
        if let Some(t) = until {
            timeout = timeout.min(ms_until(t, now));
        }
        // Never spin on a rounded-down fractional remainder or a burst of missed deadlines.
        d.wait(timeout.max(1));
    }
    if dirty.is_some() {
        storage.save(&c)?;
    }
    layers.clear();
    drop(gpu);
    if let Some(path) = report {
        let bytes = serde_json::to_vec_pretty(&presentations).map_err(|e| e.to_string())?;
        config::atomic_write(path, &bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "explicit offscreen D3D11 test, no windows, tray or registry writes"]
    fn native_pack_reload_and_fallback() {
        use crate::contracts::FrameUniforms;
        use std::fs;
        let base = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("native-pack-{}", std::process::id()));
        let dir = base.join("eyes").join("local");
        fs::create_dir_all(&dir).unwrap();
        let manifest = dir.join("manifest.json");
        let file = dir.join("eye.hlsl");
        fs::write(
            &manifest,
            br#"{"version":1,"name":"Local QA","shader":"eye.hlsl"}"#,
        )
        .unwrap();
        let vs="float4 VSMain(uint id:SV_VertexID):SV_Position {float2 p=float2((id<<1)&2,id&2);return float4(p*float2(2,-2)+float2(-1,1),0,1);}";
        fn center(g: &Gpu) -> [u8; 3] {
            let mut t = g.offscreen_target(64, 64).unwrap();
            let f = FrameUniforms {
                screen: [64., 64., 1. / 64., 1. / 64.],
                eye: [0.5, 0.5, 1., 1.],
                ..Default::default()
            };
            g.draw(&mut t, &f).unwrap();
            let bytes = g.read_rgba(&t).unwrap();
            let i = (32 * 64 + 32) * 4;
            bytes[i..i + 3].try_into().unwrap()
        }
        let mut active = ActivePack {
            id: None,
            source: None,
            material_abi: 2,
        };
        let packs = Packs::new(base.clone());
        let mut sel = Some("local".to_owned());
        let mut gpu = None;

        fs::write(
            &file,
            format!("{vs} float4 PSMain():SV_Target {{ return float4(1,0,0,1); }}"),
        )
        .unwrap();
        assert!(active.select(&packs, &mut sel, &mut gpu, |msg| panic!("{msg}")));
        assert_eq!(center(gpu.as_ref().unwrap()), [255, 0, 0]);
        fs::write(
            &file,
            format!("{vs} float4 PSMain():SV_Target {{ return float4(0,1,0,1); }}"),
        )
        .unwrap();
        assert!(active.select(&packs, &mut sel, &mut gpu, |msg| panic!("{msg}")));
        assert_eq!(center(gpu.as_ref().unwrap()), [0, 255, 0]);
        fs::write(&file, "int incomplete = ;").unwrap();
        let mut notice = String::new();
        assert!(!active.select(&packs, &mut sel, &mut gpu, |s| notice = s.to_owned()));
        assert_eq!(sel.as_deref(), Some("local"));
        assert_eq!(active.id, sel);
        assert!(!notice.is_empty());
        assert_eq!(center(gpu.as_ref().unwrap()), [0, 255, 0]);
        assert_eq!(center(&active.restore().unwrap()), [0, 255, 0]);
        sel = None;
        assert!(active.select(&packs, &mut sel, &mut gpu, |s| panic!("{s}")));
        assert_ne!(center(gpu.as_ref().unwrap()), [0, 255, 0]);
        fs::remove_file(file).unwrap();
        fs::remove_file(manifest).unwrap();
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(base.join("eyes")).unwrap();
        fs::remove_dir(base).unwrap();
    }
    #[test]
    #[ignore = "D3D11 and native settings on an unswitched test desktop"]
    fn native_catalog_focus_and_refresh() {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
        let _desktop = unsafe { crate::ui::probe::Isolated::new().unwrap() };
        let mut c = Config {
            fps_limit: 1,
            ..Default::default()
        };
        let monitors = [0, 1].map(|i| MonitorInfo {
            id: i.to_string(),
            width: 640,
            height: 360,
            left: -640 * i,
            top: 0,
            dpi: 96,
            primary: i == 0,
            refresh_hz: if i == 0 { 165 } else { 144 },
        });
        let mut ui = Ui::isolated(&c, &monitors);
        ui.click_sample(true, &c).unwrap();
        assert_eq!(ui.click_sample(false, &c).unwrap(), (false, 0.));
        let mut perf = PerformanceController::new();
        perf.sync_monitors(&monitors);
        let mut gpu = Some(Gpu::new().unwrap());
        let mut layers = monitors
            .iter()
            .map(|m| Layer {
                monitor: m.clone(),
                anim: Animation::new(1),
                last: None,
                edited: None,
                target: gpu
                    .as_ref()
                    .unwrap()
                    .offscreen_target(m.width, m.height)
                    .unwrap(),
            })
            .collect::<Vec<_>>();
        let mut active = ActivePack {
            id: None,
            source: None,
            material_abi: 2,
        };
        let packs = Packs::new(
            std::env::current_dir()
                .unwrap()
                .join("target/no-external-eyes"),
        );
        let mut seen = vec![];
        let now = Instant::now();
        let mut records = vec![];
        for i in [6, 1, 7, 2, 8, 3, 4, 5, 0] {
            let focus = ui.press_card(i);
            let commands = ui.take_commands();
            let [UiCommand::SelectDesign(d)] = commands.as_slice() else {
                panic!("expected exactly one selection")
            };
            let old = c.clone();
            config::design(&mut c, *d);
            if old.eye_pack != c.eye_pack {
                assert!(active.select(&packs, &mut c.eye_pack, &mut gpu, |e| panic!("{e}")));
            }
            perf.request_refresh();
            ui.sync(&c, &monitors, false, &[]);
            perf.poll(now, true, false);
            for l in &mut layers {
                l.edited = Some(now);
            }
            render_layers(
                &mut layers,
                &mut perf,
                gpu.as_ref(),
                now,
                &c,
                active.material_abi,
                None,
                false,
                &ui,
                true,
                &mut records,
            )
            .unwrap();
            assert_eq!(records.len(), 2);
            records.clear();
            assert_eq!(unsafe { GetFocus() }, focus);
            let frames = layers
                .iter()
                .map(|l| gpu.as_ref().unwrap().read_rgba(&l.target).unwrap())
                .collect::<Vec<_>>();
            assert_eq!(frames[0], frames[1]);
            assert!(!seen.contains(&frames[0]));
            seen.push(frames[0].clone());
            perf.request_refresh();
            for l in &mut layers {
                l.edited = Some(now);
            }
            render_layers(
                &mut layers,
                &mut perf,
                gpu.as_ref(),
                now,
                &c,
                active.material_abi,
                None,
                true,
                &ui,
                true,
                &mut records,
            )
            .unwrap();
            assert!(
                records.is_empty()
                    && layers
                        .iter()
                        .all(|l| l.last.is_none() && l.edited.is_some())
            );
        }
    }
    #[test]
    fn settings_preview_debounce_latest_only() {
        let mut p = SettingsPreview::default();
        let n = Instant::now();
        let c = Config::default();
        p.queue(c.clone(), PreviewPose::Center, n);
        let mut next = c.clone();
        next.size = 0.42;
        let later = n + Duration::from_millis(120);
        p.queue(next.clone(), PreviewPose::Stress, later);
        assert!(p.take_if_due(n + PREVIEW_DEBOUNCE).is_none());
        assert_eq!(
            p.take_if_due(later + PREVIEW_DEBOUNCE),
            Some((next, PreviewPose::Stress))
        );
        assert!(p.take_if_due(n + Duration::from_secs(3)).is_none());
        p.queue(c, PreviewPose::Idle, n);
        p.clear();
        assert!(p.deadline().is_none());
    }
    #[test]
    fn preview_poses_and_legacy_material_mode() {
        let c = Config {
            material: crate::contracts::MaterialSettings {
                mode: crate::contracts::MaterialMode::Braille,
                ..Default::default()
            },
            ..Default::default()
        };
        let (center, _) = settings_frame(&c, PreviewPose::Center);
        let (side, _) = settings_frame(&c, PreviewPose::Side);
        let (idle, a) = settings_frame(&c, PreviewPose::Idle);
        let (stress, _) = settings_frame(&c, PreviewPose::Stress);
        assert!(center.motion[0].abs() < 0.05 && center.motion[1].abs() < 0.05);
        assert!(side.motion[0] > 0.5 && side.motion[1] < -0.2);
        assert!(idle.eye[3] > 0.99 && a.idle_visual() > 0.5);
        assert!(stress.shape[3] > 0.99 && stress.motion[2] < center.motion[2] * 0.5);
        assert_eq!(look_for(&c, 2, Some(&a)).material0[0], 2.);
        assert_eq!(look_for(&c, 1, None).material0[0], 0.);
    }
    #[test]
    #[ignore = "explicit hardware offscreen thumbnail test, no windows or tray"]
    fn native_settings_preview_real_frame() {
        let g = Gpu::new().unwrap();
        let pack = ActivePack {
            id: None,
            source: None,
            material_abi: 2,
        };
        let mut preview = SettingsPreview::default();
        let c = Config::default();
        let image = preview
            .render(&c, PreviewPose::Center, &pack, Some(&g))
            .unwrap();
        let (frame, anim) = settings_frame(&c, PreviewPose::Center);
        assert_eq!(
            image,
            g.offscreen_rgba_with_look(&frame, &look_for(&c, 2, Some(&anim)))
                .unwrap()
        );
        assert!(image
            .chunks_exact(4)
            .any(|p| p[..3].iter().any(|&v| v > 64)));
        let mut next = c;
        config::preset(&mut next, crate::contracts::Preset::Terminal);
        next.size = 0.5;
        let adjusted = preview
            .render(&next, PreviewPose::Center, &pack, Some(&g))
            .unwrap();
        assert_ne!(image, adjusted);
        next.eye_pack = Some("unselected".into());
        assert!(preview
            .render(&next, PreviewPose::Center, &pack, Some(&g))
            .is_err());
        assert!(preview.temporary.is_none());

        // With desktop rendering unavailable, a locally accepted shader uses one
        // reusable temporary hardware renderer, released once the page is hidden.
        let source=b"float4 VSMain(uint id:SV_VertexID):SV_Position {float2 p=float2((id<<1)&2,id&2);return float4(p*float2(2,-2)+float2(-1,1),0,1);} float4 PSMain():SV_Target {return float4(0,0,1,1);}";
        let custom = ActivePack {
            id: Some("local".into()),
            source: Some(source.to_vec()),
            material_abi: 1,
        };
        next.eye_pack = custom.id.clone();
        let pixels = preview
            .render(&next, PreviewPose::Center, &custom, None)
            .unwrap();
        let i = ((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize;
        assert_eq!(&pixels[i..i + 4], &[0, 0, 255, 255]);
        let cached = preview.temporary.as_ref().unwrap() as *const Gpu;
        let _ = preview
            .render(&next, PreviewPose::Center, &custom, None)
            .unwrap();
        assert_eq!(cached, preview.temporary.as_ref().unwrap() as *const Gpu);
        preview.clear();
        assert!(preview.temporary.is_none() && !preview.temporary_attempted);
    }
    #[test]
    fn millisecond_wait_ceil() {
        let n = Instant::now();
        assert_eq!(ms_until(n + Duration::from_micros(1100), n), 2);
        assert_eq!(ms_until(n, n), 0);
    }
}
