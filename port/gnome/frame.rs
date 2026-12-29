//! Render the same authored Vulkan shaders, animation and particles as preview,
//! directly to an offscreen texture. Never capture the desktop or make a window.
use super::{
    desktop,
    wire::{fit, Request},
};
use crate::gpu::{self, EyeRenderer, SoftwarePolicy};
use std::time::{Duration, Instant};
use std::{fs::File, os::unix::fs::FileExt, sync::mpsc::Receiver};
use voideye_core::{
    animation::{look_for, Animation},
    contracts::{Config, MonitorInfo},
    input::Pointer,
};

struct Target {
    size: [u32; 2],
    pitch: u32,
    tex: wgpu::Texture,
    view: wgpu::TextureView,
    read: wgpu::Buffer,
}
impl Target {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let [w, h] = size;
        let pitch = (w * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("GNOME eye frame"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("GNOME frame transfer"),
            size: u64::from(pitch) * u64::from(h),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            size,
            pitch,
            tex,
            view,
            read,
        }
    }
}
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    eye: EyeRenderer,
    software: Option<SoftwarePolicy>,
    screens: Vec<Screen>,
    cold: bool,
    scale: f64,
    slow: u32,
    fast: u32,
}
struct Screen {
    id: String,
    target: Option<Target>,
    anim: Box<Animation>,
    pointer: Pointer,
    last: Instant,
    design: String,
}
impl Renderer {
    pub fn new(cfg: &Config) -> Result<Self, String> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: std::env::var("VOIDEYE_GPU_SOFTWARE").as_deref() == Ok("1"),
        }))
        .ok_or("GNOME wallpaper: no Vulkan adapter")?;
        let info = adapter.get_info();
        eprintln!(
            "Desktop bridge renderer: {} ({:?}, {:?})",
            info.name, info.backend, info.device_type
        );
        let software = SoftwarePolicy::from_adapter(&adapter);
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("GNOME background"),
                required_features: wgpu::Features::empty(),
                required_limits: gpu::required_limits(&adapter)?,
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .map_err(|e| e.to_string())?;
        let eye = EyeRenderer::new(
            &device,
            wgpu::TextureFormat::Rgba8Unorm,
            crate::wallpaper::shader_key(cfg)?,
        )?;
        Ok(Self {
            device,
            queue,
            eye,
            software,
            screens: Vec::new(),
            cold: true,
            scale: 1.0,
            slow: 0,
            fast: 0,
        })
    }
    pub fn screen(&mut self, index: usize, id: &str, cfg: &Config) {
        let now = Instant::now();
        if self.screens.get(index).is_some_and(|s| s.id == id) {
            return;
        }
        self.screens.truncate(index);
        self.screens.push(Screen {
            id: id.into(),
            target: None,
            anim: Box::new(Animation::new(0x474e_4f4d45)),
            pointer: Pointer::new(now),
            last: now,
            design: cfg.design_key(),
        })
    }
    pub fn check_shader(&mut self, candidate: crate::shader::ShaderKey) -> Result<(), String> {
        let old = self.eye.active_shader();
        self.eye.ensure_shader(&self.device, candidate)?;
        self.eye.ensure_shader(&self.device, old)
    }
    pub fn rate(&self, fps: u32, count: usize) -> u32 {
        self.software
            .map_or(fps, |p| p.rate(fps, count))
            .clamp(1, 60)
    }
    // Require sustained pressure or headroom. A shader warm-up or a single
    // missed deadline must not trigger a resize and another allocation.
    pub fn adapt(&mut self, elapsed: Duration, budget: Duration) {
        if self.software.is_some() {
            return;
        }
        self.slow = if elapsed > budget { self.slow + 1 } else { 0 };
        self.fast = if elapsed < budget.mul_f32(0.55) {
            self.fast + 1
        } else {
            0
        };
        if self.slow >= 12 {
            self.scale = (self.scale - 0.125).max(0.5);
            self.slow = 0;
        } else if self.fast >= 180 {
            self.scale = (self.scale + 0.125).min(1.0);
            self.fast = 0;
        }
    }
    pub fn retain(&mut self, count: usize) {
        self.screens.truncate(count);
    }
    pub fn reset(&mut self, i: usize, now: Instant) {
        if let Some(s) = self.screens.get_mut(i) {
            s.reset(now);
            s.target = None;
        }
    }
    pub fn submit(
        &mut self,
        index: usize,
        id: &str,
        r: Request,
        cfg: &Config,
        count: usize,
        plasma: bool,
    ) -> Result<Pending, String> {
        self.screen(index, id, cfg);
        let screen = &mut self.screens[index];
        let now = Instant::now();
        if screen.design != cfg.design_key()
            || now.duration_since(screen.last) > Duration::from_secs(2)
        {
            screen.reset(now);
            screen.design = cfg.design_key();
        }
        let [w, h] = [u32::from(r.width), u32::from(r.height)];
        let info = MonitorInfo {
            id: id.to_owned(),
            left: 0,
            top: 0,
            width: w,
            height: h,
            refresh_hz: 60,
            dpi: 96,
            primary: true,
        };
        let mut size = if plasma {
            fit(r.width, r.height)
        } else {
            desktop::size(
                r,
                count,
                self.scale,
                self.device.limits().max_texture_dimension_2d,
            )
        };
        if let Some(policy) = self.software {
            size = policy.wallpaper_size(w, h, count);
        }
        if screen.target.as_ref().map(|t| t.size) != Some(size) {
            screen.target = Some(Target::new(&self.device, size));
        }
        let t = screen.target.as_ref().unwrap();
        // GNOME reports an observed desktop press, including short taps.
        // Prime a release for this discrete edge; Plasma still samples levels.
        if !plasma && r.down {
            screen.pointer.sample(now, r.xy, false, true, cfg);
        }
        let sample = screen
            .pointer
            .sample(now, r.xy, r.down, r.xy.is_none(), cfg);
        let (m, s) = gpu::scaled_input(&info, sample, size);
        let dt = (now - screen.last).as_secs_f32().min(0.25);
        screen.last = now;
        let f = screen.anim.frame(
            &m,
            cfg,
            s,
            dt,
            self.software
                .map_or(cfg.quality, |p| p.quality(cfg.quality)),
        );
        self.eye
            .ensure_shader(&self.device, crate::wallpaper::shader_key(cfg)?)?;
        let look = look_for(cfg, 2, Some(&screen.anim));
        self.eye
            .prepare(&self.queue, &f, &look, screen.anim.particles_uniform());
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("GNOME frame"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.view,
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
            self.eye.draw(&mut pass);
        }
        let [w, h] = size;
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &t.tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &t.read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(t.pitch),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(enc.finish()));
        let slice = t.read.slice(..);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        slice.map_async(wgpu::MapMode::Read, move |v| {
            let _ = tx.send(v);
        });
        Ok(Pending {
            index,
            size,
            pitch: t.pitch,
            rx,
        })
    }
    pub fn finish(&mut self, job: Pending, destination: Destination<'_>) -> Result<(), String> {
        let Pending {
            index,
            size: [w, h],
            rx,
            ..
        } = job;
        let t = self.screens[index].target.as_ref().unwrap();
        let start = Instant::now();
        // The first lavapipe submission can lazily compile a large fragment
        // shader. Later frames use a short normal deadline.
        let cold_cpu = self.software.is_some() && self.cold;
        let limit = Duration::from_secs(if cold_cpu { 55 } else { 12 });
        loop {
            let _ = self.device.poll(wgpu::Maintain::Poll);
            match rx.try_recv() {
                Ok(v) => {
                    v.map_err(|e| e.to_string())?;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    return Err("GPU readback disconnected".into())
                }
                Err(_) if start.elapsed() > limit => {
                    // This is the dedicated wallpaper child, never the settings process.
                    // Dropping a stuck wgpu submission can itself wait then panic.
                    // Exit nonzero; the kernel closes the socket and the Shell removes the actor.
                    eprintln!("VoidEye: desktop bridge stopped: Vulkan queue did not return frame {}x{} within {}s; try Preview or a hardware Vulkan adapter.",w,h,limit.as_secs());
                    std::process::exit(1);
                }
                Err(_) => std::thread::sleep(Duration::from_micros(450)),
            }
        }
        self.cold = false;
        let mapped = t.read.slice(..).get_mapped_range();
        let result = match destination {
            Destination::Shared(file, offset) => file.write_all_at(&mapped, offset),
            Destination::Plasma(pixels) => {
                pixels.clear();
                for row in mapped.chunks_exact(t.pitch as usize) {
                    pixels.extend_from_slice(&row[..4 * w as usize]);
                }
                Ok(())
            }
        };
        drop(mapped);
        t.read.unmap();
        result.map_err(|e| e.to_string())
    }
}
impl Screen {
    fn reset(&mut self, now: Instant) {
        self.anim.reset_transient_effects();
        self.pointer.reset(now);
        self.last = now;
    }
}
pub enum Destination<'a> {
    Shared(&'a File, u64),
    Plasma(&'a mut Vec<u8>),
}
pub struct Pending {
    index: usize,
    pub size: [u32; 2],
    pub pitch: u32,
    rx: Receiver<Result<(), wgpu::BufferAsyncError>>,
}
