//! Render the same authored Vulkan shaders, animation and particles as preview,
//! directly to an offscreen texture. Never capture the desktop or make a window.
use super::wire::{fit, Request};
use crate::gpu::{self, EyeRenderer, SoftwarePolicy};
use std::time::{Duration, Instant};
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
    target: Option<Target>,
    pub pixels: Vec<u8>,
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
        eprintln!("Desktop bridge renderer: {} ({:?}, {:?})",info.name, info.backend, info.device_type);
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
        let now = Instant::now();
        Ok(Self {
            device,
            queue,
            eye,
            software,
            target: None,
            pixels: Vec::new(),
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
    pub fn rate(&self, fps: u32) -> u32 {
        self.software.map_or(fps, |p| p.rate(fps, 1)).clamp(1, 20)
    }
    pub fn reset(&mut self, now: Instant) {
        self.anim.reset_transient_effects();
        self.pointer.reset(now);
        self.last = now;
    }
    pub fn render(&mut self, r: Request, cfg: &Config) -> Result<[u32; 2], String> {
        let now = Instant::now();
        if self.design != cfg.design_key() || now.duration_since(self.last) > Duration::from_secs(2)
        {
            self.reset(now);
            self.design = cfg.design_key();
        }
        let [w, h] = [u32::from(r.width), u32::from(r.height)];
        let info = MonitorInfo {
            id: "GNOME primary".into(),
            left: 0,
            top: 0,
            width: w,
            height: h,
            refresh_hz: 60,
            dpi: 96,
            primary: true,
        };
        let size = self
            .software
            .map_or_else(|| fit(r.width, r.height), |p| p.wallpaper_size(w, h, 1));
        if self.target.as_ref().map(|t| t.size) != Some(size) {
            self.target = Some(Target::new(&self.device, size));
        }
        let t = self.target.as_ref().unwrap();
        let sample = self.pointer.sample(now, r.xy, r.down, r.xy.is_none(), cfg);
        let (m, s) = gpu::scaled_input(&info, sample, size);
        let dt = (now - self.last).as_secs_f32().min(0.25);
        self.last = now;
        let f = self.anim.frame(
            &m,
            cfg,
            s,
            dt,
            self.software
                .map_or(cfg.quality, |p| p.quality(cfg.quality)),
        );
        self.eye
            .ensure_shader(&self.device, crate::wallpaper::shader_key(cfg)?)?;
        let look = look_for(cfg, 2, Some(&self.anim));
        self.eye
            .prepare(&self.queue, &f, &look, self.anim.particles_uniform());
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
        let start = Instant::now();
        // The first lavapipe submission can lazily compile a large fragment
        // shader. Later frames use a short normal deadline.
        let cold_cpu = self.software.is_some() && self.pixels.is_empty();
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
                Err(_) => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        self.pixels.clear();
        {
            let mapped = slice.get_mapped_range();
            for row in mapped.chunks_exact(t.pitch as usize) {
                self.pixels.extend_from_slice(&row[..4 * w as usize]);
            }
        }
        t.read.unmap();
        Ok(size)
    }
}
