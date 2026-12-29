//! Only the native surface owner differs from the X11 host. Use the authored eye/particles pipeline.
use super::super::{check_extent, surface_format, DeviceHealth};
use crate::{
    gpu::{self, EyeRenderer, SoftwarePacer, SoftwarePolicy, SoftwareTarget},
    shader::ShaderKey,
};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WaylandDisplayHandle,
    WaylandWindowHandle, WindowHandle,
};
use std::{
    ptr::NonNull,
    sync::Arc,
    time::{Duration, Instant},
};
use voideye_core::{
    animation::{self, Animation},
    contracts::{Config, MonitorInfo},
    input::Sample,
};
use wayland_client::{protocol::wl_surface::WlSurface, Connection, Proxy};

struct Handles {
    conn: Connection,
    surface: WlSurface,
}
impl HasWindowHandle for Handles {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let p = NonNull::new(self.surface.id().as_ptr().cast()).ok_or(HandleError::Unavailable)?;
        // The Wayland event loop owns the live role and destroys it only AFTER dropping the GPU.
        Ok(unsafe { WindowHandle::borrow_raw(WaylandWindowHandle::new(p).into()) })
    }
}
impl HasDisplayHandle for Handles {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let p = NonNull::new(self.conn.display().id().as_ptr().cast())
            .ok_or(HandleError::Unavailable)?;
        // A clone of Connection is held by the native SurfaceTarget until surface destruction.
        Ok(unsafe { DisplayHandle::borrow_raw(WaylandDisplayHandle::new(p).into()) })
    }
}
pub(super) struct Output {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    health: DeviceHealth,
    sc: wgpu::SurfaceConfiguration,
    format: wgpu::TextureFormat,
    wl: WlSurface,
    scale: i32,
    configured: bool,
    renderer: EyeRenderer,
    key: ShaderKey,
    info: MonitorInfo,
    anim: Animation,
    soft: Option<SoftwarePolicy>,
    pacer: SoftwarePacer,
    small: Option<SoftwareTarget>,
    last: Instant,
    retries: u8,
}
impl Output {
    pub fn new(
        instance: &wgpu::Instance,
        conn: Connection,
        wl: WlSurface,
        id: &str,
        key: ShaderKey,
    ) -> Result<Self, String> {
        let handles = Arc::new(Handles {
            conn,
            surface: wl.clone(),
        });
        let surface = instance
            .create_surface(handles)
            .map_err(|e| e.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
        }))
        .ok_or("No GPU adapter for native Wayland background")?;
        let limits = gpu::required_limits(&adapter)?;
        let soft = SoftwarePolicy::from_adapter(&adapter);
        let caps = surface.get_capabilities(&adapter);
        let format = surface_format(
            &caps.formats,
            adapter
                .get_downlevel_capabilities()
                .flags
                .contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS),
        )?;
        let render_format = format.remove_srgb_suffix();
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("Wayland background"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .map_err(|e| e.to_string())?;
        let health = DeviceHealth::install(&device);
        let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            *caps.alpha_modes.first().ok_or("No surface alpha mode")?
        };
        let sc = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: 1,
            height: 1,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 1,
            alpha_mode,
            view_formats: if render_format == format {
                vec![]
            } else {
                vec![render_format]
            },
        };
        let renderer = EyeRenderer::new(
            &device,
            if soft.is_some() {
                wgpu::TextureFormat::Rgba8Unorm
            } else {
                render_format
            },
            key,
        )?;
        Ok(Self {
            surface,
            device,
            queue,
            health,
            sc,
            format: render_format,
            wl,
            scale: 0,
            configured: false,
            renderer,
            key,
            info: MonitorInfo {
                id: id.to_owned(),
                left: 0,
                top: 0,
                width: 1,
                height: 1,
                refresh_hz: 60,
                dpi: 96,
                primary: false,
            },
            anim: Animation::new(animation::seed(id)),
            soft,
            pacer: SoftwarePacer::default(),
            small: None,
            last: Instant::now(),
            retries: 0,
        })
    }
    pub fn rate(&self, hz: u32, n: usize) -> u32 {
        self.soft.map_or(hz, |s| s.rate(hz, n)).max(1)
    }
    // Check adapter acceptance without committing a half-complete switch across outputs.
    pub fn check_shader(&mut self, candidate: ShaderKey) -> Result<(), String> {
        self.renderer.ensure_shader(&self.device, candidate)?;
        self.renderer.ensure_shader(&self.device, self.key)
    }
    pub fn reset(&mut self) {
        self.anim.reset_transient_effects();
        self.last = Instant::now()
    }
    pub fn forget_time(&mut self, t: Instant) {
        self.last = t
    }
    pub fn draw(
        &mut self,
        size: [u32; 2],
        scale: i32,
        cfg: &Config,
        key: ShaderKey,
        n: usize,
        hz: u32,
        before_present: impl FnOnce(),
    ) -> Result<bool, String> {
        self.health.check()?;
        let now = Instant::now();
        if let Some(s) = self.soft {
            if !self.pacer.ready(now, s.rate(hz, n), &self.device) {
                return Ok(false);
            }
        }
        if key != self.key {
            self.renderer.ensure_shader(&self.device, key)?;
            self.key = key
        }
        if !self.configured || size != [self.sc.width, self.sc.height] || scale != self.scale {
            check_extent(
                size[0],
                size[1],
                self.device.limits().max_texture_dimension_2d,
            )?;
            self.wl.set_buffer_scale(scale);
            self.scale = scale;
            self.sc.width = size[0];
            self.sc.height = size[1];
            self.device.push_error_scope(wgpu::ErrorFilter::Validation);
            self.surface.configure(&self.device, &self.sc);
            if let Some(e) = pollster::block_on(self.device.pop_error_scope()) {
                return Err(format!("Wayland surface configure: {e}"));
            }
            self.health.check()?;
            self.configured = true;
        }
        let tex = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Timeout) => return Ok(false),
            Err(wgpu::SurfaceError::Outdated | wgpu::SurfaceError::Lost) if self.retries < 3 => {
                self.configured = false;
                self.retries += 1;
                return Ok(false);
            }
            Err(e) => return Err(format!("Wayland background swapchain: {e}")),
        };
        self.retries = 0;
        self.info.width = size[0];
        self.info.height = size[1];
        self.info.dpi = (scale * 96) as u32;
        // No wl_seat is bound: neither synthetic pointer samples nor phantom clicks.
        // An unknown pointer must not make an otherwise visible wallpaper sleep forever.
        let sample = Sample {
            xy: [0, 0],
            known: false,
            speed: 0.,
            stress: 0.,
            click_pulse: Default::default(),
            idle: Duration::ZERO,
        };
        let dt = now
            .saturating_duration_since(self.last)
            .as_secs_f32()
            .min(0.1);
        self.last = now;
        let f = if let Some(s) = self.soft {
            let dim = s.wallpaper_size(size[0], size[1], n);
            if self.small.as_ref().is_none_or(|t| t.size != dim) {
                self.small = Some(SoftwareTarget::new(&self.device, dim, self.format)?);
            }
            let (m, p) = gpu::scaled_input(&self.info, sample, dim);
            self.anim.frame(&m, cfg, p, dt, s.quality(cfg.quality))
        } else {
            self.anim.frame(&self.info, cfg, sample, dt, cfg.quality)
        };
        self.renderer.prepare(
            &self.queue,
            &f,
            &animation::look_for(cfg, 2, Some(&self.anim)),
            self.anim.particles_uniform(),
        );
        let view = tex.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.format),
            ..Default::default()
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        let color = |v| {
            Some(wgpu::RenderPassColorAttachment {
                view: v,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        {
            let at = [color(self.small.as_ref().map(|s| &s.view).unwrap_or(&view))];
            let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Wayland eye"),
                color_attachments: &at,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.renderer.draw(&mut r);
        }
        if let Some(small) = &self.small {
            let at = [color(&view)];
            let mut r = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Wayland scale"),
                color_attachments: &at,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            small.draw(&mut r);
        }
        let began = Instant::now();
        self.queue.submit(Some(enc.finish()));
        before_present();
        tex.present();
        if self.soft.is_some() {
            self.pacer.submitted(began, &self.queue);
        }
        self.health.check()?;
        Ok(true)
    }
}
