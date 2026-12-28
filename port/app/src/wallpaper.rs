use crate::{
    gpu::{self, EyeRenderer, SoftwarePacer, SoftwarePolicy, SoftwareTarget},
    platform,
    shader::ShaderKey,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime},
};
use voideye_core::{
    animation::{self, Animation},
    config::{self, Store},
    contracts::{Config, MonitorInfo},
    input::Pointer,
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    monitor::MonitorHandle,
    window::{Window, WindowId},
};

#[cfg(any(test, all(target_os = "macos", target_arch = "x86_64")))]
#[path = "intel_metal_policy.rs"]
pub(crate) mod intel_metal_policy;
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
use intel_metal_policy as intel;

pub(crate) fn shader_key(c: &Config) -> Result<ShaderKey, String> {
    crate::shader::for_pack(c.eye_pack.as_deref())
}

fn monitor_info(m: &MonitorHandle) -> MonitorInfo {
    let p = m.position();
    let s = m.size();
    let label = m
        .name()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    // Persist an output identity, not its current resolution, rotation or desktop origin.
    #[cfg(target_os = "linux")]
    let id = {
        use winit::platform::x11::MonitorHandleExtX11;
        if label.trim().is_empty() {
            format!("Output #{}", m.native_id())
        } else {
            label
        }
    };
    #[cfg(target_os = "macos")]
    let id = {
        use winit::platform::macos::MonitorHandleExtMacOS;
        format!("Display #{} ({label})", m.native_id())
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let id = if label.trim().is_empty() {
        "Display".to_owned()
    } else {
        label
    };
    MonitorInfo {
        id,
        left: p.x,
        top: p.y,
        width: s.width,
        height: s.height,
        refresh_hz: m.refresh_rate_millihertz().unwrap_or(60_000).div_ceil(1000),
        dpi: (96.0 * m.scale_factor()).round().clamp(48.0, 1000.0) as u32,
        primary: false,
    }
}
fn preview_info(window: &Window) -> MonitorInfo {
    let s = window.inner_size();
    MonitorInfo {
        id: "Preview".into(),
        left: 0,
        top: 0,
        width: s.width.max(1),
        height: s.height.max(1),
        refresh_hz: 60,
        dpi: (96.0 * window.scale_factor()).round() as u32,
        primary: true,
    }
}

// Used only for topology changes, never persisted in the configuration.
type Topology = (String, i32, i32, u32, u32, u32, u32);
fn topology(m: &MonitorInfo) -> Topology {
    (
        m.id.clone(),
        m.left,
        m.top,
        m.width,
        m.height,
        m.refresh_hz,
        m.dpi,
    )
}

fn displays(
    loop_: &ActiveEventLoop,
    selected: &[String],
    collapse_mirrors: bool,
) -> Result<Vec<(MonitorHandle, MonitorInfo)>, String> {
    let mut list: Vec<_> = loop_
        .available_monitors()
        .map(|m| {
            let i = monitor_info(&m);
            (m, i)
        })
        .filter(|(_, i)| selected.is_empty() || selected.contains(&i.id))
        .collect();
    list.sort_by(|(_, a), (_, b)| a.id.cmp(&b.id));
    let mut ids = HashMap::new();
    let mut rects = HashSet::new();
    let mut out = Vec::new();
    for (m, i) in list {
        if i.width == 0 || i.height == 0 {
            continue;
        }
        let geom = (i.left, i.top, i.width, i.height);
        if let Some(old) = ids.insert(i.id.clone(), geom) {
            if old != geom {
                return Err(format!("Ambiguous display identity {:?} names different outputs; no desktop layer created.",i.id));
            }
            continue;
        }
        // Cloned outputs can share an origin even with different backing scales. Do not stack a second wallpaper.
        if collapse_mirrors && !rects.insert((i.left, i.top)) {
            continue;
        }
        out.push((m, i));
    }
    Ok(out)
}

#[derive(Default, Clone)]
struct DeviceHealth(Arc<Mutex<Option<String>>>);
impl DeviceHealth {
    fn record(&self, why: String) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert(why);
    }
    fn check(&self) -> Result<(), String> {
        match self.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            Some(why) => Err(why.clone()),
            None => Ok(()),
        }
    }
    fn install(device: &wgpu::Device) -> Self {
        let health = Self::default();
        let a = health.clone();
        let b = health.clone();
        device.set_device_lost_callback(move |reason, msg| {
            a.record(format!("GPU device lost ({reason:?}): {msg}"))
        });
        device.on_uncaptured_error(Box::new(move |err| {
            b.record(format!("GPU operation failed: {err}"))
        }));
        health
    }
}
fn surface_format(
    formats: &[wgpu::TextureFormat],
    views: bool,
) -> Result<wgpu::TextureFormat, String> {
    use wgpu::TextureFormat::*;
    formats.iter().copied().find(|f|matches!(f,Rgba8Unorm|Bgra8Unorm))
        .or_else(||if views{formats.iter().copied().find(|f|matches!(f,Rgba8UnormSrgb|Bgra8UnormSrgb))}else{None})
        .ok_or_else(||format!("Surface offers no supported 8-bit UNORM target or compatible non-sRGB view: {formats:?}"))
}
fn check_extent(w: u32, h: u32, limit: u32) -> Result<(), String> {
    if w == 0 || h == 0 || w > limit || h > limit {
        return Err(format!(
            "Surface {w}x{h} cannot be configured (GPU maximum {limit})"
        ));
    }
    Ok(())
}
fn configure(
    surface: &wgpu::Surface<'_>,
    device: &wgpu::Device,
    sc: &wgpu::SurfaceConfiguration,
    health: &DeviceHealth,
    _window: &Window,
    _backend: wgpu::Backend,
) -> Result<(), String> {
    health.check()?;
    check_extent(
        sc.width,
        sc.height,
        device.limits().max_texture_dimension_2d,
    )?;
    device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    surface.configure(device, sc);
    let invalid = pollster::block_on(device.pop_error_scope());
    let oom = pollster::block_on(device.pop_error_scope());
    if let Some(err) = invalid.or(oom) {
        return Err(format!(
            "Cannot configure wallpaper surface {}x{}: {err}",
            sc.width, sc.height
        ));
    }
    health.check()?;
    // wgpu-hal 24 disables CAMetalLayer's finite nextDrawable timeout on
    // every configure. Restore Apple's documented one-second timeout on
    // our existing Metal layer; a hidden staging view may not expose it yet.
    #[cfg(target_os = "macos")]
    if _backend == wgpu::Backend::Metal {
        if !platform::enable_drawable_timeout(_window)? {
            eprintln!("macOS Metal layer unavailable during configuration; will verify before drawable acquisition");
        }
    }
    Ok(())
}

struct Output {
    // Surface drops before window. Arc also keeps the raw handles alive.
    surface: wgpu::Surface<'static>,
    backend: wgpu::Backend,
    health: DeviceHealth,
    topology: Topology,
    retries: u8,
    retry_after: Option<Instant>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: EyeRenderer,
    software: Option<SoftwarePolicy>,
    soft_target: Option<SoftwareTarget>,
    soft_pacer: SoftwarePacer,
    last_software_black: bool,
    presented: u64,
    sc: wgpu::SurfaceConfiguration,
    render_format: wgpu::TextureFormat,
    window: Arc<Window>,
    info: MonitorInfo,
    animation: Animation,
    pointer: Pointer,
    local_cursor: Option<[i32; 2]>,
    local_button: bool,
    last: Instant,
    occluded: bool,
    zero: bool,
    #[cfg(target_os = "linux")]
    power_paused: bool,
    #[cfg(target_os = "macos")]
    mac_power: platform::macos_power::OutputGate,
    #[cfg(target_os = "macos")]
    first_frame_reported: bool,
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    intel_frame: Option<IntelFrameFence>,
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    intel_first_retired: bool,
}
fn check_attachment(window: &Window) -> Result<(), String> {
    if platform::healthy(window) {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        Err(platform::attachment_error(window))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Wallpaper attachment is no longer safe; stopping.".into())
    }
}

#[cfg(target_os = "linux")]
impl Drop for Output {
    fn drop(&mut self) {
        platform::detach(&self.window);
    }
}
impl Output {
    fn new(
        window: Arc<Window>,
        instance: &wgpu::Instance,
        mut info: MonitorInfo,
        cfg: &Config,
        _desktop: bool,
    ) -> Result<Self, String> {
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("Surface: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or("No compatible rendering adapter")?;
        let software = SoftwarePolicy::from_adapter(&adapter);
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        let paravirtual = _desktop && adapter.get_info().backend == wgpu::Backend::Metal
            && intel::paravirtual_adapter(&adapter.get_info().name);
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        let software = if paravirtual {
            // Hosted Apple Paravirtual Metal labels itself DiscreteGpu.
            // Unlike physical Intel/AMD GPUs it has extreme draw latency.
            Some(SoftwarePolicy::for_intel_paravirtual())
        } else {
            software
        };
        if let Some(policy) = software {
            #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
            if paravirtual {
                eprintln!("Intel paravirtual Metal fallback: {} — up to {} FPS, scaled authored shader; profile unchanged",adapter.get_info().name,policy.fps);
            } else {
                eprintln!("CPU graphics fallback: {} — up to {} FPS, reduced resolution and shader quality; settings are unchanged",adapter.get_info().name,policy.fps);
            }
            #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
            eprintln!("CPU graphics fallback: {} — up to {} FPS, reduced resolution and shader quality; settings are unchanged",adapter.get_info().name,policy.fps);
        }
        let limits = gpu::required_limits(&adapter)?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("VoidEye"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .map_err(|e| format!("GPU device: {e}"))?;
        let health = DeviceHealth::install(&device);
        let backend = adapter.get_info().backend;
        let caps = surface.get_capabilities(&adapter);
        let views = adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS);
        let format = surface_format(&caps.formats, views)?;
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            *caps.alpha_modes.first().ok_or("No surface alpha modes")?
        };
        let s = window.inner_size();
        let render_format = format.remove_srgb_suffix();
        let present_mode = wgpu::PresentMode::Fifo;
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        let present_mode = if paravirtual && caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
            // The virtual WindowServer may delay vsync presents. The app
            // already paces its frames; physical Intel keeps FIFO.
            wgpu::PresentMode::Immediate
        } else {
            present_mode
        };
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if _desktop && backend == wgpu::Backend::Metal {
            eprintln!("Intel Metal output: adapter={} mode={present_mode:?} paravirtual={paravirtual}",adapter.get_info().name);
        }
        let sc = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: s.width.max(1),
            height: s.height.max(1),
            present_mode,
            #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
            desired_maximum_frame_latency: if _desktop && backend == wgpu::Backend::Metal { 1 } else { 2 },
            #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: if render_format == format {
                vec![]
            } else {
                vec![render_format]
            },
        };
        let zero = s.width == 0 || s.height == 0;
        if !zero {
            configure(&surface, &device, &sc, &health, &window, backend)?;
        }
        let topology = topology(&info);
        info.width = sc.width;
        info.height = sc.height;
        let renderer = EyeRenderer::new(
            &device,
            if software.is_some() {
                wgpu::TextureFormat::Rgba8Unorm
            } else {
                render_format
            },
            shader_key(cfg)?,
        )?;
        let seed = animation::seed(&info.id);
        let now = Instant::now();
        Ok(Self {
            surface,
            backend,
            health,
            topology,
            retries: 0,
            retry_after: None,
            device,
            queue,
            renderer,
            software,
            soft_target: None,
            soft_pacer: SoftwarePacer::default(),
            last_software_black: false,
            presented: 0,
            sc,
            render_format,
            window,
            info,
            animation: Animation::new(seed),
            pointer: Pointer::new(now),
            local_cursor: None,
            local_button: false,
            last: now,
            occluded: false,
            zero,
            #[cfg(target_os = "linux")]
            power_paused: false,
            #[cfg(target_os = "macos")]
            mac_power: platform::macos_power::OutputGate::default(),
            #[cfg(target_os = "macos")]
            first_frame_reported: false,
            #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
            intel_frame: None,
            #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
            intel_first_retired: false,
        })
    }

    fn resize(&mut self, size: PhysicalSize<u32>) -> Result<(), String> {
        self.health.check()?;
        let was_zero = self.zero;
        self.zero = size.width == 0 || size.height == 0;
        if self.zero {
            return Ok(());
        }
        if !was_zero && (self.sc.width, self.sc.height) == (size.width, size.height) {
            return Ok(());
        }
        self.sc.width = size.width;
        self.sc.height = size.height;
        configure(
            &self.surface,
            &self.device,
            &self.sc,
            &self.health,
            &self.window,
            self.backend,
        )?;
        self.info.width = size.width;
        self.info.height = size.height;
        self.retries = 0;
        self.retry_after = None;
        self.last_software_black = false;
        self.last = Instant::now();
        Ok(())
    }

    fn renderable(&self) -> bool {
        #[cfg(target_os = "linux")]
        if self.power_paused { return false; }
        #[cfg(target_os = "macos")]
        if !self.mac_power.can_render() {
            return false;
        }
        !self.zero && !self.occluded
    }

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    fn poll_intel_frame(&mut self) -> Result<bool, String> {
        let empty = self.device.poll(wgpu::Maintain::Poll).is_queue_empty();
        self.health.check()?;
        let confirmed = self.intel_frame.as_ref().map(|f| f.completed.load(Ordering::Acquire));
        if !intel::frame_retired(empty, confirmed) {
            return Ok(false);
        }
        if let Some(frame) = self.intel_frame.take() {
            if !self.intel_first_retired {
                self.intel_first_retired = true;
                eprintln!("macOS wallpaper runtime: first verified GPU frame and fenced Metal presentation retired in {}ms output={}",
                    frame.began.elapsed().as_millis(), self.info.id);
            }
        }
        Ok(true)
    }

    fn draw(&mut self, cfg: &Config, desktop: bool, displays: usize, _lease_closed: &AtomicBool) -> Result<(), String> {
        self.health.check()?;
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if desktop && _lease_closed.load(Ordering::Acquire) {
            return Ok(());
        }
        if self.retry_after.is_some_and(|t| Instant::now() < t) {
            return Ok(());
        }
        if !self.renderable() {
            self.last = Instant::now();
            return Ok(());
        }
        let now = Instant::now();
        #[cfg(target_os = "macos")]
        if desktop && (!self.mac_power.frame_due(now) || platform::macos_power::output(&self.window).sleeping()) {
            self.last = now;
            return Ok(());
        }
        if let Some(policy) = self.software {
            if !self
                .soft_pacer
                .ready(now, policy.rate(cfg.fps_limit, displays), &self.device)
            {
                return Ok(());
            }
        }
        // Intel Metal can queue several slow frames on the hosted GPU. Do
        // not let more authored draws accumulate. This is nonblocking and
        // leaves real Apple Silicon rendering unchanged.
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if desktop
            && self.backend == wgpu::Backend::Metal
            && !self.poll_intel_frame()?
        {
            let input = platform::poll(&self.window, &self.info);
            check_attachment(&self.window)?;
            self.pointer.sample(
                now,
                input.pointer,
                input.left_down,
                input.suppress_click,
                cfg,
            );
            return Ok(());
        }
        let dt = now
            .saturating_duration_since(self.last)
            .as_secs_f32()
            .min(if self.software.is_some() { 1.0 } else { 0.10 });
        self.last = now;
        let sample = if desktop {
            let input = platform::poll(&self.window, &self.info);
            check_attachment(&self.window)?;
            #[cfg(target_os = "macos")]
            {
                if !platform::visible_verified(&self.window) {
                    self.pointer.reset(now);
                    return Ok(());
                }
                // The native transparent staging window may have started at
                // 1x1; verify the surface size before the first rendered frame.
                let size = self.window.inner_size();
                if (self.sc.width, self.sc.height) != (size.width, size.height) {
                    self.resize(size)?;
                    self.pointer.reset(now);
                    return Ok(());
                }
            }
            self.pointer.sample(
                now,
                input.pointer,
                input.left_down,
                input.suppress_click,
                cfg,
            )
        } else {
            self.pointer
                .sample(now, self.local_cursor, self.local_button, false, cfg)
        };
        let frame = if let Some(policy) = self.software {
            let size = policy.wallpaper_size(self.info.width, self.info.height, displays);
            if self.soft_target.as_ref().is_none_or(|t| t.size != size) {
                self.soft_target =
                    Some(SoftwareTarget::new(&self.device, size, self.render_format)?);
                self.last_software_black = false;
                let scaled_kind = if cfg!(all(target_os = "macos", target_arch = "x86_64")) && self.backend == wgpu::Backend::Metal { "Scaled Metal" } else { "CPU" };
                eprintln!(
                    "{scaled_kind} eye target: {}x{} for {}x{} output",
                    size[0], size[1], self.info.width, self.info.height
                );
            }
            let (m, input) = gpu::scaled_input(&self.info, sample, size);
            self.animation
                .frame(&m, cfg, input, dt, policy.quality(cfg.quality))
        } else {
            self.animation
                .frame(&self.info, cfg, sample, dt, cfg.quality)
        };
        let black = self.software.is_some() && frame.clock[2] >= 0.995;
        // The last opaque-black swapchain image is already on screen. The timer
        // still samples the pointer and animation, so movement wakes it up.
        if black && self.last_software_black {
            return Ok(());
        }
        let look = animation::look_for(cfg, 2, Some(&self.animation));
        // Layer backing can be installed/replaced during AppKit staging or a
        // resize. Verify the exact owned layer before any potentially blocking
        // nextDrawable call, not just at initial construction.
        #[cfg(target_os = "macos")]
        if self.backend == wgpu::Backend::Metal && !platform::enable_drawable_timeout(&self.window)?
        {
            return Err("Visible Metal surface has no independently identified drawable layer; stopped before potentially unbounded acquisition.".into());
        }
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if desktop && _lease_closed.load(Ordering::Acquire) {
            return Ok(());
        }
        let target = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                if self.retries >= 3 {
                    return Err("Surface stayed lost/outdated after 3 reconfigurations; stopped instead of retrying indefinitely.".into());
                }
                self.retries += 1;
                self.last_software_black = false;
                configure(
                    &self.surface,
                    &self.device,
                    &self.sc,
                    &self.health,
                    &self.window,
                    self.backend,
                )?;
                self.retry_after =
                    Some(Instant::now() + Duration::from_millis(100u64 << self.retries));
                return Ok(());
            }
            Err(wgpu::SurfaceError::Timeout) => {
                self.retry_after = Some(Instant::now() + Duration::from_millis(100));
                return Ok(());
            }
            Err(e) => return Err(format!("Surface acquisition: {e}")),
        };
        self.retries = 0;
        self.retry_after = None;
        // A lease may close during nextDrawable (bounded by the native
        // timeout). Releasing the unsubmitted target queues no author work.
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if desktop && _lease_closed.load(Ordering::Acquire) {
            drop(target);
            return Ok(());
        }
        // write_buffer stages uploads until the next submit; do NOT enqueue them for unavailable swapchain frames.
        self.renderer.prepare(
            &self.queue,
            &frame,
            &look,
            self.animation.particles_uniform(),
        );
        let view = target.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.render_format),
            ..Default::default()
        });
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Eye frame"),
            });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Eye"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.soft_target.as_ref().map(|t| &t.view).unwrap_or(&view),
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.renderer.draw(&mut pass);
        }
        if let Some(soft) = &self.soft_target {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("CPU scaled presentation"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            soft.draw(&mut pass);
        }
        let began = Instant::now();
        self.queue.submit(Some(enc.finish()));
        target.present();
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if desktop && self.backend == wgpu::Backend::Metal {
            // WGPU 24 Metal HAL commits Present on the same MTLCommandQueue
            // but outside wgpu's tracked submit fence. Queue a *signal-only*
            // empty submission after it; wait for its actual completion,
            // not just for the preceding render command or elapsed time.
            let completed = Arc::new(AtomicBool::new(false));
            let done = completed.clone();
            self.queue.submit(std::iter::empty::<wgpu::CommandBuffer>());
            self.queue.on_submitted_work_done(move || done.store(true, Ordering::Release));
            self.intel_frame = Some(IntelFrameFence { began, completed });
        }
        #[cfg(target_os = "macos")]
        if desktop {
            self.mac_power.submitted(Instant::now());
        }
        if self.software.is_some() {
            self.soft_pacer.submitted(began, &self.queue);
            self.last_software_black = black;
        }
        self.presented = self.presented.saturating_add(1);
        self.health.check()?;
        #[cfg(target_os = "macos")]
        if desktop && !self.first_frame_reported {
            self.first_frame_reported = true;
            eprintln!("macOS wallpaper runtime: first verified GPU frame submitted");
        }
        Ok(())
    }
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
struct IntelFrameFence {
    began: Instant,
    completed: Arc<AtomicBool>,
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
#[derive(Default)]
struct IntelLeaseSignal {
    eof_at: std::sync::OnceLock<Instant>,
    completed: AtomicBool,
}

#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
struct IntelLeaseDrain {
    began: Instant,
    withdrawn_at: Instant,
}

struct App {
    instance: wgpu::Instance,
    outputs: HashMap<WindowId, Output>,
    cfg: Config,
    config_dir: PathBuf,
    stamp: Option<(SystemTime, u64)>,
    desktop: bool,
    next: Instant,
    reload_at: Instant,
    topology_at: Instant,
    input_at: Instant,
    #[cfg(target_os = "linux")]
    power: Option<platform::linux_power::SessionPower>,
    #[cfg(target_os = "linux")]
    power_at: Instant,
    #[cfg(target_os = "macos")]
    mac_power: platform::macos_power::Snapshot,
    #[cfg(target_os = "macos")]
    mac_power_at: Instant,
    duration: Option<Duration>,
    until: Option<Instant>,
    startup_deadline: Option<Instant>,
    presented: u64,
    error: Option<String>,
    control_closed: Arc<AtomicBool>,
    lease_exit_reported: bool,
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    intel_signal: Arc<IntelLeaseSignal>,
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    intel_drain: Option<IntelLeaseDrain>,
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    intel_abandon_teardown: bool,
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    intel_outputs_released: bool,
    #[cfg(target_os = "macos")]
    all_ready_reported: bool,
}
impl App {
    fn stop_from_lease(&mut self, loop_: &ActiveEventLoop) -> bool {
        if !self.control_closed.load(Ordering::Acquire) {
            return false;
        }
        let first = !self.lease_exit_reported;
        if first {
            self.lease_exit_reported = true;
            eprintln!("VoidEye lease: main loop accepted stop");
        }
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if self.desktop
            && (self.intel_drain.is_some()
                || self.intel_abandon_teardown
                || self
                    .outputs
                    .values()
                    .any(|o| o.backend == wgpu::Backend::Metal))
        {
            return self.stop_intel_metal(loop_);
        }
        #[cfg(target_os = "macos")]
        if first && self.desktop {
            for out in self.outputs.values() {
                platform::stop_wallpaper(&out.window);
            }
        }
        loop_.exit();
        true
    }

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    fn fail_intel_drain(&mut self, loop_: &ActiveEventLoop, why: String) -> bool {
        for out in self.outputs.values() {
            platform::stop_wallpaper(&out.window);
        }
        // Rust's wgpu destructor waits on the last submission, then panics
        // rather than destroy GPU resources still in use. Keep the owned
        // GPU resources alive until this child exits unsuccessfully.
        self.intel_abandon_teardown = true;
        eprintln!("VoidEye lease: {why}; clean GPU teardown not verified");
        self.error = Some(why);
        loop_.exit();
        true
    }

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    fn stop_intel_metal(&mut self, loop_: &ActiveEventLoop) -> bool {
        if self.intel_abandon_teardown || self.intel_outputs_released {
            loop_.exit();
            return true;
        }
        if self.intel_drain.is_none() {
            let began = self.intel_signal.eof_at.get().copied().unwrap_or_else(Instant::now);
            // Validate every committed attachment before deliberate withdrawal.
            // Stop the owned background windows promptly, retaining the Metal
            // surfaces/resources so in-flight work can actually finish.
            let safe = self.outputs.values()
                .filter(|o| platform::visible_verified(&o.window))
                .try_for_each(|o| check_attachment(&o.window));
            if let Err(reason) = safe {
                return self.fail_intel_drain(loop_, reason);
            }
            for out in self.outputs.values() {
                platform::stop_wallpaper(&out.window);
            }
            self.intel_drain = Some(IntelLeaseDrain { began, withdrawn_at: Instant::now() });
            eprintln!("VoidEye lease: Intel Metal queue drain started; owned windows withdrawing (no new rendering)");
        }
        // After intentional native order-out, the old visible-alpha guard
        // must not be used as if these windows were still visible. Confirm
        // withdrawal, keep the genuine AppKit loop running and poll the
        // fenced queue. No new frame, drawable, present, or GPU reset.
        let withdrawn = self.outputs.values().all(|o| platform::wallpaper_withdrawn(&o.window));
        let mut pending = 0;
        let mut oldest = Duration::ZERO;
        let mut failure = None;
        for out in self.outputs.values_mut() {
            if let Some(frame) = &out.intel_frame {
                oldest = oldest.max(frame.began.elapsed());
            }
            let ready = if out.backend == wgpu::Backend::Metal {
                out.poll_intel_frame()
            } else {
                let empty = out.device.poll(wgpu::Maintain::Poll).is_queue_empty();
                out.health.check().map(|()| empty)
            };
            match ready {
                Ok(false) => pending += 1,
                Ok(true) => {}
                Err(reason) => { failure = Some(reason); break; }
            }
        }
        if let Some(reason) = failure {
            return self.fail_intel_drain(loop_, reason);
        }
        let drain = self.intel_drain.as_ref().unwrap();
        let elapsed = drain.began.elapsed();
        match intel::drain_decision(pending, withdrawn, elapsed, drain.withdrawn_at.elapsed()) {
            intel::DrainDecision::Wait => {
                loop_.set_control_flow(ControlFlow::WaitUntil(Instant::now()+Duration::from_millis(12)));
                true
            }
            intel::DrainDecision::Failed => self.fail_intel_drain(
                loop_,
                format!("{pending} Intel Metal output(s) still pending (oldest fenced frame {}ms, withdrawn={withdrawn}) after {}ms since EOF",
                        oldest.as_millis(), elapsed.as_millis()),
            ),
            intel::DrainDecision::Ready => {
                eprintln!("VoidEye lease: Intel fenced Metal queue drained and native windows withdrawn in {}ms", elapsed.as_millis());
                // Drop Surface/Queue/Window on the active AppKit loop only
                // after real tail fences, withdrawal and a compositor turn.
                eprintln!("VoidEye lease: Intel Metal output resource release started");
                self.outputs.clear();
                self.intel_outputs_released = true;
                eprintln!("VoidEye lease: Intel Metal output resources released on active AppKit loop");
                loop_.exit();
                true
            }
        }
    }

    fn fail(&mut self, loop_: &ActiveEventLoop, message: String) {
        for out in self.outputs.values() {
            out.window.set_visible(false);
        }
        self.error = Some(message);
        loop_.exit();
    }
    fn create(&mut self, loop_: &ActiveEventLoop) -> Result<(), String> {
        if !self.outputs.is_empty() {
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        {
            self.all_ready_reported = false;
        }
        if self.desktop {
            platform::validate_session()?;
            #[cfg(target_os = "macos")]
            {
                platform::prepare_wallpaper_app()?;
                platform::macos_power::begin();
                self.mac_power = platform::macos_power::snapshot();
                if self.mac_power.economical() {
                    eprintln!("macOS wallpaper power: 15 FPS runtime FPS cap (battery/Low Power Mode)");
                }
                self.mac_power_at = Instant::now();
            }
            for (m, info) in displays(loop_, &self.cfg.monitors, true)? {
                let attrs = Window::default_attributes()
                    .with_title("VoidEye Wallpaper")
                    .with_visible(false)
                    .with_active(false)
                    .with_decorations(false)
                    .with_resizable(false)
                    .with_position(m.position())
                    .with_inner_size(m.size());
                let window = Arc::new(
                    loop_
                        .create_window(platform::attributes(attrs))
                        .map_err(|e| e.to_string())?,
                );
                let out = Output::new(window.clone(), &self.instance, info, &self.cfg, true)?;
                #[cfg(target_os = "macos")]
                {
                    use winit::platform::macos::MonitorHandleExtMacOS;
                    platform::attach_display(&window, m.native_id())?;
                }
                #[cfg(not(target_os = "macos"))]
                platform::attach(&window)?;
                #[cfg(target_os = "macos")]
                let out = {
                    let mut out = out;
                    out.mac_power.update(self.mac_power, platform::macos_power::output(&window), self.cfg.gaming_mode, false);
                    out
                };
                self.outputs.insert(window.id(), out);
            }
            // With a selected monitor temporarily unplugged, keep no desktop windows. The topology timer reattaches it when it returns.
            // Native attachment owns visibility. AppKit orders without activation only after all surfaces succeed.
            #[cfg(target_os = "macos")]
            for out in self.outputs.values() {
                platform::show(&out.window)?;
            }
        } else {
            let window = Arc::new(
                loop_
                    .create_window(
                        Window::default_attributes()
                            .with_title("VoidEye — preview")
                            .with_inner_size(PhysicalSize::new(960, 540)),
                    )
                    .map_err(|e| e.to_string())?,
            );
            let info = preview_info(&window);
            let out = Output::new(window.clone(), &self.instance, info, &self.cfg, false)?;
            self.outputs.insert(window.id(), out);
        }
        Ok(())
    }
    fn reload(&mut self, loop_: &ActiveEventLoop) -> Result<(), String> {
        let stamp = stamp(&self.config_dir);
        if stamp == self.stamp {
            return Ok(());
        }
        self.stamp = stamp;
        let store = Store::open(self.config_dir.clone());
        if let Some(warning) = store.warning.as_deref() {
            eprintln!("{warning} Previous wallpaper settings kept.");
            return Ok(());
        }
        let mut next = store.config();
        config::validate(&mut next);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(id)=next.eye_pack.as_deref().filter(|id|crate::shader::linux_packs::is_local(id)) {
            // Validate every device before committing an active local pack. If
            // any rejects it, restore the actual previous pipeline on each output.
            let previous:Vec<_>=self.outputs.iter().map(|(id,out)|(*id,out.renderer.active_shader())).collect();
            if let Err(e)=crate::shader::linux_packs::checked(id,|key|{
                for out in self.outputs.values_mut(){out.renderer.ensure_shader(&out.device,key)?;}
                Ok(())
            }){
                for (id,key) in previous {
                    if let Some(out)=self.outputs.get_mut(&id){out.renderer.ensure_shader(&out.device,key)?;}
                }
                eprintln!("{e} Previous wallpaper kept.");return Ok(());
            }
        }
        if next == self.cfg {
            return Ok(());
        }
        let key = match shader_key(&next) {
            Ok(k) => k,
            Err(e) => {
                eprintln!("{e} Previous wallpaper kept.");
                return Ok(());
            }
        };
        let switched = next.design_key() != self.cfg.design_key();
        if self.desktop && next.monitors != self.cfg.monitors {
            for out in self.outputs.values() {
                out.window.set_visible(false);
            }
            self.outputs.clear();
            self.cfg = next;
            return self.create(loop_);
        }
        for out in self.outputs.values_mut() {
            out.renderer.ensure_shader(&out.device, key)?;
            if switched {
                out.animation.reset_transient_effects();
                out.pointer.reset(Instant::now());
            }
        }
        self.cfg = next;
        Ok(())
    }
}
fn stamp(dir: &std::path::Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(dir.join("VoidEye.json")).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl ApplicationHandler for App {
    fn resumed(&mut self, loop_: &ActiveEventLoop) {
        if self.stop_from_lease(loop_) {
            return;
        }
        if let Err(e) = self.create(loop_) {
            self.fail(loop_, e);
        }
    }
    fn window_event(&mut self, loop_: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        if self.stop_from_lease(loop_) {
            return;
        }
        if matches!(ev, WindowEvent::CloseRequested) {
            loop_.exit();
            return;
        }
        #[cfg(target_os = "linux")]
        if self.desktop
            && matches!(ev, WindowEvent::MouseInput { .. })
            && self.outputs.contains_key(&id)
        {
            self.fail(loop_,"Unexpected mouse input targeted wallpaper; stopped to protect interactive desktop.".into());
            return;
        }
        let displays = self.outputs.len();
        let Some(out) = self.outputs.get_mut(&id) else {
            return;
        };
        match ev {
            WindowEvent::Resized(s) => {
                #[cfg(target_os = "macos")]
                if self.desktop && (!platform::visible_verified(&out.window) || !out.mac_power.can_render()) {
                    // Hidden staging or suspended desktop: keep GPU resources
                    // unchanged until committed/resumed. draw() syncs the size.
                    return;
                }
                #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
                if self.desktop && out.backend == wgpu::Backend::Metal && out.intel_frame.is_some() {
                    // Metal configure can wait on queue work. The next
                    // verified/fenced draw will sync the current size.
                    return;
                }
                if let Err(e) = out.resize(s) {
                    self.fail(loop_, e);
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                #[cfg(target_os = "macos")]
                if self.desktop && (!platform::visible_verified(&out.window) || !out.mac_power.can_render()) {
                    out.info.dpi = (96.0 * out.window.scale_factor()).round() as u32;
                    return;
                }
                #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
                if self.desktop && out.backend == wgpu::Backend::Metal && out.intel_frame.is_some() {
                    out.info.dpi = (96.0 * out.window.scale_factor()).round() as u32;
                    return;
                }
                let s = out.window.inner_size();
                if let Err(e) = out.resize(s) {
                    self.fail(loop_, e);
                    return;
                }
                out.info.dpi = (96.0 * out.window.scale_factor()).round() as u32;
            }
            WindowEvent::Occluded(b) => {
                #[cfg(target_os = "macos")]
                if self.desktop && b != out.occluded {
                    let now = Instant::now();
                    out.pointer.reset(now);
                    out.animation.reset_transient_effects();
                    out.last_software_black = false;
                    if !b { self.next = now; }
                }
                out.occluded = b;
                out.last = Instant::now();
            }
            WindowEvent::CursorMoved { position, .. } if !self.desktop => {
                out.local_cursor = Some([position.x.round() as i32, position.y.round() as i32]);
            }
            WindowEvent::CursorLeft { .. } if !self.desktop => {
                out.local_cursor = None;
                out.local_button = false;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if !self.desktop => {
                out.local_button = state == ElementState::Pressed;
            }
            WindowEvent::Focused(false) if !self.desktop => {
                out.local_button = false;
            }
            WindowEvent::RedrawRequested => {
                let previous = out.presented;
                if let Err(e) = out.draw(&self.cfg, self.desktop, displays, &self.control_closed) {
                    self.fail(loop_, e);
                    return;
                }
                self.presented = self
                    .presented
                    .saturating_add(out.presented.saturating_sub(previous));
                if self.until.is_none()
                    && self.duration.is_some()
                    && !self.outputs.is_empty()
                    && self.outputs.values().all(|o| o.presented > 0)
                {
                    self.until = self.duration.map(|d| Instant::now() + d);
                    self.startup_deadline = None;
                }
            }
            _ => {}
        }
    }
    fn user_event(&mut self, loop_: &ActiveEventLoop, _: ()) {
        self.stop_from_lease(loop_);
    }
    fn about_to_wait(&mut self, loop_: &ActiveEventLoop) {
        let now = Instant::now();
        if self.stop_from_lease(loop_) {
            return;
        }
        if self.until.is_some_and(|t| now >= t) {
            loop_.exit();
            return;
        }
        if self.startup_deadline.is_some_and(|t| now >= t) {
            self.fail(
                loop_,
                "Timed smoke: no frame presented on every selected output within startup deadline."
                    .into(),
            );
            return;
        }
        for out in self.outputs.values() {
            if out.software.is_some() {
                out.soft_pacer.poll_pending(&out.device);
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(power) = self.power.as_ref().filter(|_| now >= self.power_at) {
            self.power_at = now + Duration::from_millis(400);
            let snapshot = power.snapshot();
            for out in self.outputs.values_mut() {
                let full = self.cfg.gaming_mode && !snapshot.paused(false, false)
                    && platform::fullscreen_on_output(&out.window, &out.info);
                let paused = snapshot.paused(self.cfg.gaming_mode, full);
                if paused != out.power_paused {
                    out.power_paused = paused;
                    out.pointer.reset(now);
                    out.animation.reset_transient_effects();
                    out.last = now;
                    out.last_software_black = false;
                    eprintln!("Linux wallpaper power: {} ({}) frames={} output={}",
                        if paused { "paused" } else { "resumed" },
                        if snapshot.paused(false, false) { "session locked" } else if full { "foreground fullscreen" } else { "visible" },
                        out.presented, out.info.id);
                    if !paused { self.next = now; }
                }
            }
        }
        #[cfg(target_os = "macos")]
        if self.desktop && now >= self.mac_power_at {
            self.mac_power_at = now + Duration::from_millis(250);
            let old = self.mac_power;
            self.mac_power = platform::macos_power::snapshot();
            if old.economical() != self.mac_power.economical() {
                eprintln!("macOS wallpaper power: {} runtime FPS cap (battery/Low Power Mode)",
                    if self.mac_power.economical() { "15 FPS" } else { "restored" });
                self.next = now;
            }
            for out in self.outputs.values_mut() {
                if out.mac_power.update(
                    self.mac_power,
                    platform::macos_power::output(&out.window),
                    self.cfg.gaming_mode,
                    platform::visible_verified(&out.window),
                ) {
                    out.pointer.reset(now);
                    out.animation.reset_transient_effects();
                    out.last = now;
                    out.last_software_black = false;
                    eprintln!("macOS wallpaper power: {} ({}) frames={} output={}",
                        if out.mac_power.can_render() { "resumed" } else { "paused" },
                        out.mac_power.reason().map_or("visible session", |r| r.description()),
                        out.presented, out.info.id);
                    if out.mac_power.can_render() { self.next = now; }
                }
            }
        }
        // Software rasterization has a deliberately low FPS cap, but pointer edges
        // must not be sampled only when a GPU frame is due. No raw device events.
        if self.desktop && now >= self.input_at {
            self.input_at = now + Duration::from_millis(40);
            let checked = self
                .outputs
                .values_mut()
                .filter(|o| o.software.is_some() && o.renderable())
                .try_for_each(|o| {
                    let input = platform::poll(&o.window, &o.info);
                    check_attachment(&o.window)?;
                    o.pointer.sample(
                        now,
                        input.pointer,
                        input.left_down,
                        input.suppress_click,
                        &self.cfg,
                    );
                    Ok::<(), String>(())
                });
            if let Err(e) = checked {
                self.fail(loop_, e);
                return;
            }
        }
        if now >= self.reload_at {
            if let Err(e) = self.reload(loop_) {
                self.fail(loop_, e);
                return;
            }
            self.reload_at = now + Duration::from_millis(250);
            // Even minimized/occluded surfaces must stop promptly on an unrecoverable device failure.
            for o in self.outputs.values_mut() {
                #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
                if self.desktop && o.backend == wgpu::Backend::Metal {
                    if let Err(e) = o.poll_intel_frame() {
                        self.fail(loop_, e);
                        return;
                    }
                    continue;
                }
                let _ = o.device.poll(wgpu::Maintain::Poll);
                if let Err(e) = o.health.check() {
                    self.fail(loop_, e);
                    return;
                }
            }
            if self.desktop {
                let result = self.outputs.values().try_for_each(|o| {
                    #[cfg(target_os = "linux")]
                    if o.power_paused {
                        platform::audit_paused(&o.window);
                        return check_attachment(&o.window);
                    }
                    #[cfg(target_os = "macos")]
                    if !o.mac_power.can_render() {
                        // Pausing author drawing does not pause native safety
                        // proof. An unsafe attachment still withdraws/fails.
                        return check_attachment(&o.window);
                    }
                    if o.zero || o.occluded {
                        let _ = platform::poll(&o.window, &o.info);
                    }
                    check_attachment(&o.window)
                });
                if let Err(reason) = result {
                    self.fail(loop_, reason);
                    return;
                }
                #[cfg(target_os = "macos")]
                if !self.all_ready_reported
                    && !self.outputs.is_empty()
                    && self
                        .outputs
                        .values()
                        .all(|o| platform::visible_verified(&o.window))
                {
                    self.all_ready_reported = true;
                    eprintln!("macOS wallpaper runtime: all selected desktop outputs independently verified");
                }
            }
        }
        if self.desktop && now >= self.topology_at {
            self.topology_at = now + Duration::from_secs(1);
            let desired: HashSet<_> = match displays(loop_, &self.cfg.monitors, true) {
                Ok(items) => items.iter().map(|(_, i)| topology(i)).collect(),
                Err(e) => {
                    self.fail(loop_, e);
                    return;
                }
            };
            let existing: HashSet<_> = self.outputs.values().map(|o| o.topology.clone()).collect();
            if desired != existing {
                for out in self.outputs.values() {
                    out.window.set_visible(false);
                }
                self.outputs.clear();
                if let Err(e) = self.create(loop_) {
                    self.fail(loop_, e);
                    return;
                }
            }
        }
        let min_refresh = self
            .outputs
            .values()
            .map(|o| o.info.refresh_hz)
            .min()
            .unwrap_or(60)
            .max(1);
        let rate = self
            .outputs
            .values()
            .filter_map(|o| o.software)
            .map(|p| p.rate(self.cfg.fps_limit, self.outputs.len()))
            .fold(self.cfg.fps_limit.clamp(1, 240).min(min_refresh), u32::min);
        #[cfg(target_os = "linux")]
        let rate = self.power.as_ref().map_or(rate, |p| p.snapshot().cap_fps(rate));
        #[cfg(target_os = "macos")]
        let rate = if self.desktop { self.mac_power.cap_fps(rate) } else { rate };
        if now >= self.next {
            self.next = now + Duration::from_secs_f64(1.0 / rate as f64);
            for out in self.outputs.values() {
                if out.renderable() {
                    #[cfg(target_os = "macos")]
                    if self.desktop {
                        // Synchronize to the actual preceding present, so a
                        // strict economy gate does not accidentally halve FPS.
                        if let Some(due) = out.mac_power.economy_deadline().filter(|&t| t > now) {
                            self.next = self.next.min(due);
                            continue;
                        }
                    }
                    out.window.request_redraw();
                }
            }
        }
        let mut wake = self.next.min(self.reload_at);
        if self.outputs.values().all(|o| !o.renderable()) {
            wake = self.reload_at;
        }
        if let Some(t) = self.until {
            wake = wake.min(t);
        }
        if let Some(t) = self.startup_deadline {
            wake = wake.min(t);
        }
        if self
            .outputs
            .values()
            .any(|o| o.software.is_some() && o.soft_pacer.pending())
        {
            wake = wake.min(now + Duration::from_millis(25));
        }
        if self.desktop
            && self
                .outputs
                .values()
                .any(|o| o.software.is_some() && o.renderable())
        {
            wake = wake.min(self.input_at);
        }
        #[cfg(target_os = "macos")]
        if self.desktop {
            wake = wake.min(self.mac_power_at);
        }
        loop_.set_control_flow(ControlFlow::WaitUntil(wake));
    }
}

#[cfg(target_os = "linux")]
#[path = "kde_layer.rs"]
mod kde_layer;
pub fn run(config_dir: PathBuf, desktop: bool, duration: Option<Duration>) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if desktop && kde_layer::is_session() {
        return kde_layer::run(config_dir, duration);
    }
    if desktop {
        platform::validate_session()?;
    }
    let mut cfg = Store::open(config_dir.clone()).config();
    config::validate(&mut cfg);
    shader_key(&cfg)?;
    let now = Instant::now();
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "macos")]
    if desktop {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder
            // Opt out of any Winit launch activation request, including the
            // cooperative false flag. The dedicated agent starts Accessory.
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activation_on_launch(false)
            .with_activate_ignoring_other_apps(false)
            .with_default_menu(false);
    }
    let event_loop = builder.build().map_err(|e| e.to_string())?;
    #[cfg(target_os = "linux")]
    if desktop {
        event_loop.listen_device_events(winit::event_loop::DeviceEvents::Never);
    }
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let control_closed = Arc::new(AtomicBool::new(false));
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    let intel_signal = Arc::new(IntelLeaseSignal::default());
    if std::env::var("VOIDEYE_CONTROL_PIPE").as_deref() == Ok("1") {
        let flag = control_closed.clone();
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        let signal = intel_signal.clone();
        let proxy = event_loop.create_proxy();
        std::thread::Builder::new()
            .name("wallpaper-control".into())
            .spawn(move || {
                let mut input = std::io::stdin().lock();
                let mut b = [0u8; 32];
                loop {
                    match std::io::Read::read(&mut input, &mut b) {
                        Ok(0) => break,
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                        Ok(_) => {}
                    }
                }
                #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
                if desktop {
                    let _ = signal.eof_at.set(Instant::now());
                }
                flag.store(true, Ordering::Release);
                eprintln!("VoidEye lease: controller pipe closed");
                // Wake Winit even while an occluded output is sleeping.
                // The atomic still covers a closed or already-exiting loop.
                let _ = proxy.send_event(());
                #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
                if desktop {
                    // Arm at *actual EOF*, not after a potentially stalled
                    // main-thread drawable call. This serves only our own
                    // dedicated wallpaper child; no other process is touched.
                    let since_eof = signal.eof_at.get().unwrap().elapsed();
                    std::thread::sleep(intel::EXIT_WATCHDOG.saturating_sub(since_eof));
                    if !signal.completed.load(Ordering::Acquire) {
                        eprintln!("VoidEye lease: Intel Metal EOF watchdog expired; teardown unverified, terminating owned child with failure");
                        std::process::exit(1);
                    }
                }
            })
            .map_err(|e| format!("Control monitor: {e}"))?;
    }
    let mut app = App {
        instance,
        outputs: HashMap::new(),
        cfg,
        stamp: stamp(&config_dir),
        config_dir,
        desktop,
        next: now,
        reload_at: now + Duration::from_millis(250),
        topology_at: now + Duration::from_secs(1),
        input_at: now,
        #[cfg(target_os = "linux")]
        power: desktop.then(platform::linux_power::SessionPower::new),
        #[cfg(target_os = "linux")]
        power_at: now,
        #[cfg(target_os = "macos")]
        mac_power: platform::macos_power::Snapshot::default(),
        #[cfg(target_os = "macos")]
        mac_power_at: now,
        duration,
        until: None,
        startup_deadline: duration.map(|_| now + Duration::from_secs(60)),
        presented: 0,
        error: None,
        control_closed,
        lease_exit_reported: false,
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        intel_signal,
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        intel_drain: None,
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        intel_abandon_teardown: false,
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        intel_outputs_released: false,
        #[cfg(target_os = "macos")]
        all_ready_reported: false,
    };
    let result = event_loop.run_app(&mut app);
    if app.control_closed.load(Ordering::Acquire) {
        eprintln!("VoidEye lease: event loop returned");
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if app.intel_abandon_teardown {
            // Native owned windows have been withdrawn. Never invoke wgpu
            // destructors on an undrained submission. This is explicitly an
            // unsuccessful exit and cannot satisfy the lease smoke.
            eprintln!("VoidEye lease: Intel Metal drain failed; exiting owned child with failure");
            std::process::exit(1);
        }
        app.outputs.clear();
        eprintln!("VoidEye lease: output teardown completed");
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        app.intel_signal.completed.store(true, Ordering::Release);
    }
    result.map_err(|e| e.to_string())?;
    if let Some(e) = app.error {
        Err(e)
    } else if duration.is_some() {
        if app.presented == 0 || app.until.is_none() {
            Err("Timed smoke ended without presenting a frame".into())
        } else {
            println!("presented frames={}", app.presented);
            Ok(())
        }
    } else {
        Ok(())
    }
}

pub fn list_monitors() -> Result<(), String> {
    struct List {
        error: Option<String>,
    }
    impl ApplicationHandler for List {
        fn resumed(&mut self, loop_: &ActiveEventLoop) {
            match displays(loop_, &[], false) {
                Ok(items) => {
                    for (_, info) in items {
                        println!("{}", info.id);
                    }
                }
                Err(e) => self.error = Some(e),
            }
            loop_.exit();
        }
        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_activation_on_launch(false)
            .with_activate_ignoring_other_apps(false)
            .with_default_menu(false);
    }
    let loop_ = builder.build().map_err(|e| e.to_string())?;
    let mut list = List { error: None };
    loop_.run_app(&mut list).map_err(|e| e.to_string())?;
    if let Some(err) = list.error {
        Err(err)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod gpu_surfaces {
    use super::*;
    #[test]
    fn hdr_does_not_shadow_a_usable_sdr_format() {
        use wgpu::TextureFormat::*;
        assert_eq!(
            surface_format(&[Rgba16Float, Bgra8UnormSrgb, Rgba8Unorm], false).unwrap(),
            Rgba8Unorm
        );
        assert_eq!(
            surface_format(&[Rgba16Float, Rgba8UnormSrgb], true).unwrap(),
            Rgba8UnormSrgb
        );
        assert!(surface_format(&[Rgba16Float, Rgba8UnormSrgb], false).is_err());
        assert!(surface_format(&[Rgba16Float], true).is_err());
    }
    #[test]
    fn checked_surface_sizes_reject_invalid_targets_before_configure() {
        assert!(check_extent(0, 512, 8192).is_err());
        assert!(check_extent(1280, 0, 8192).is_err());
        assert!(check_extent(5121, 1080, 5120).is_err());
        assert!(check_extent(5120, 2880, 5120).is_ok());
    }
    #[test]
    fn device_loss_retains_first_root_cause() {
        let health = DeviceHealth::default();
        let callback = health.clone();
        assert!(health.check().is_ok());
        callback.record("adapter removed".into());
        health.record("surface invalid".into());
        assert_eq!(health.check().unwrap_err(), "adapter removed");
    }
}
