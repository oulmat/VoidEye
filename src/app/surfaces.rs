//! Desktop windows, per-monitor render targets, and recovery after a topology or device change.
use super::{packs::ActivePack, Runtime};
use crate::{
    animation::{look_for, seed, Animation},
    contracts::{i18n::lfmt, Config, Design, MonitorInfo},
    desktop::{self, Desktop},
    performance::PerformanceController,
    renderer::{Gpu, Target},
    ui::Ui,
};
use std::time::{Duration, Instant};

pub(super) struct SurfaceRecovery {
    pub(super) rebuild_at: Option<Instant>,
    pub(super) health_at: Instant,
    retry: Duration,
    last_error: String,
}
impl SurfaceRecovery {
    pub(super) fn new(start: Instant) -> Self {
        Self {
            rebuild_at: Some(start),
            health_at: start + Duration::from_secs(2),
            retry: Duration::from_secs(1),
            last_error: String::new(),
        }
    }
}

pub(super) struct Layer {
    pub(super) monitor: MonitorInfo,
    pub(super) target: Target,
    pub(super) anim: Animation,
    pub(super) last: Option<Instant>,
    pub(super) edited: Option<Instant>,
    pub(super) repaint_pending: bool,
    pub(super) occlusion_repaint_sent: bool,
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
            repaint_pending: !preview,
            occlusion_repaint_sent: false,
        });
    }
    *layers = new_layers;
    Ok(())
}
fn remember_surface_error(ui: &mut Ui, msg: String, prev: &mut String) {
    if msg != *prev {
        ui.notify(&lfmt!(
            "Rendering paused. {msg} Retrying automatically.",
            "Рендеринг приостановлен. {msg} Повторная попытка будет выполнена автоматически."
        ));
        *prev = msg;
    }
}

impl Runtime {
    pub(super) fn recover_surfaces(&mut self, now: Instant, inactive: bool) {
        if !inactive && now >= self.surfaces.health_at {
            if self.surfaces.rebuild_at.is_none()
                && !self.layers.is_empty()
                && !self.desktop.healthy()
            {
                self.surfaces.rebuild_at = Some(now);
            }
            self.surfaces.health_at = now + Duration::from_secs(2);
        }
        if !inactive && self.surfaces.rebuild_at.is_some_and(|t| now >= t) {
            // Re-enumerate on actual topology change/recovery, not on every frame.
            let reset = desktop::enumerate_monitors().and_then(|list| {
                self.monitors = list;
                self.ui
                    .sync(&self.config, &self.monitors, self.paused, &self.names);
                init_layers(
                    &mut self.desktop,
                    &mut self.gpu,
                    &mut self.layers,
                    &self.monitors,
                    &self.config,
                    self.preview,
                    self.salt,
                    &self.active_pack,
                )
            });
            match reset {
                Ok(()) => {
                    let selected = self
                        .layers
                        .iter()
                        .map(|l| l.monitor.clone())
                        .collect::<Vec<_>>();
                    self.performance.sync_monitors(&selected);
                    self.surfaces.rebuild_at = None;
                    self.surfaces.retry = Duration::from_secs(1);
                    self.surfaces.last_error.clear();
                }
                Err(e) => self.device_failed(now, e),
            }
        }
    }

    pub(super) fn device_failed(&mut self, now: Instant, e: String) {
        self.layers.clear();
        self.gpu = None;
        let _ = self.desktop.sync(&[], self.preview); // Remove stale windows so original wallpaper is immediately visible.
        self.performance.sync_monitors(&[]);
        remember_surface_error(&mut self.ui, e, &mut self.surfaces.last_error);
        self.surfaces.rebuild_at = Some(now + self.surfaces.retry);
        self.surfaces.retry = (self.surfaces.retry * 2).min(Duration::from_secs(10));
    }
}

/// DXGI_STATUS_OCCLUDED is a positive HRESULT but did not display a frame.
pub(super) fn present_completed(hr: windows::core::HRESULT) -> bool {
    hr.0 == 0
}

pub(super) fn render_layers(
    layers: &mut [Layer],
    surfaces: &[desktop::Surface],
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
                click_pulse: crate::input::ClickPulse::default(),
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
                Ok(hr) if !present_completed(hr) => {
                    // A stale layered desktop may stay occluded until Explorer
                    // receives an invalidation. Break that cycle once, without
                    // counting the occluded frame as presented or polling forever.
                    let first_occluded = hr == windows::Win32::Foundation::DXGI_STATUS_OCCLUDED
                        && l.repaint_pending
                        && !l.occlusion_repaint_sent;
                    if first_occluded {
                        if let Some(s) = surfaces.iter().find(|s| s.monitor.id == l.monitor.id) {
                            s.repaint_after_present();
                        }
                        l.occlusion_repaint_sent = true;
                    }
                    if first_occluded
                        || l.edited.is_some_and(|t| {
                            now.saturating_duration_since(t) < Duration::from_millis(200)
                        })
                    {
                        perf.retry_present(&l.monitor, now);
                    }
                }
                Ok(hr) => {
                    if l.repaint_pending {
                        if let Some(s) = surfaces.iter().find(|s| s.monitor.id == l.monitor.id) {
                            s.repaint_after_present();
                        }
                        l.repaint_pending = false;
                        l.occlusion_repaint_sent = false;
                    }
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
