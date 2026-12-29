//! D3D11 renderer shared across outputs. DXGI/COM resources are RAII-owned.
use crate::contracts::{Design, FrameUniforms, LookUniforms};

pub const MAX_PARTICLES: usize = 704;
pub const CORRUPTED_PARTICLES: usize = 96;

/// Optional GPU constant buffer b2 carrying detached eye fragments
/// for Terminal (exact ASCII eye cells) and Corrupted (source-coupled eye tiles).
/// Bound only for built-in classic shader; Eye Packs and untouched presets ignore it.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug)]
pub struct ParticleUniforms {
    /// x=active count, y=effect envelope, z=preset tag (2=Terminal,4=Corrupted), w=pitch
    pub meta: [f32; 4],
    /// min_x, min_y, max_x, max_y in eye `p`-space (q / 0.56)
    pub bounds: [f32; 4],
    /// 2 float4s per slot:
    /// a = (pos_x, pos_y, origin_x, origin_y)
    /// b = (pitch, lag, glitch, age_norm) for Terminal, (half_w, half_h, seed, age_norm) otherwise
    pub slots: [[f32; 4]; MAX_PARTICLES * 2],
    // Terminal only. Two float4s capture the dynamic state at detachment.
    pub birth: [[f32; 4]; MAX_PARTICLES * 2],
    // 64 x 32 tiles. Low/high 16 bits = flying/peeling list (one-based).
    pub heads: [u32; 64 * 32],
    pub links: [[u32; 4]; MAX_PARTICLES],
}
impl Default for ParticleUniforms {
    fn default() -> Self {
        Self {
            meta: [0.; 4],
            bounds: [0.; 4],
            slots: [[0.; 4]; MAX_PARTICLES * 2],
            birth: [[0.; 4]; MAX_PARTICLES * 2],
            heads: [0; 64 * 32],
            links: [[0; 4]; MAX_PARTICLES],
        }
    }
}
use std::{cell::Cell, ffi::c_void, slice};
use windows::{
    core::Interface,
    Win32::{
        Foundation::{HMODULE, HWND, RECT},
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
};

const _: () = assert!(std::mem::size_of::<FrameUniforms>() == 112);
const _: () = assert!(std::mem::size_of::<LookUniforms>() == 80);
const _: () = assert!(std::mem::size_of::<ParticleUniforms>() == 64544);

// Keep one immutable snapshot per immediate context. Compare actual GPU bytes:
// signed zero/NaN payloads cannot make cached state diverge from the buffer.
#[inline]
fn look_key(l: &LookUniforms) -> [[u32; 4]; 5] {
    [
        l.material0,
        l.material1,
        l.material2,
        l.material3,
        l.geometry,
    ]
    .map(|v| v.map(f32::to_bits))
}
// Full-screen or expanded shader effects are opt-in only for the actual built-in
// classic program. Thresholds mirror PSMain exactly; calm/sleep/legacy packs retain
// the small eye scissor. This does not change surface lifetime or Present.
#[inline]
fn effect_scissor(
    f: &FrameUniforms,
    builtin_classic: bool,
    has_particles: bool,
) -> Option<(f32, f32)> {
    const NORMAL: (f32, f32) = (0.66, 0.44);
    if !builtin_classic {
        return Some(NORMAL);
    }
    let id = f.effects[3];
    // Void fades to black inside these half-extents (voidPlate, q = .56 * p).
    // Only the short tidal impulse opens the scissor, never the plasma tail.
    if (2.5..3.5).contains(&id) {
        let pull = f.clock[1].clamp(0., 1.);
        return if f.clock[2] < 0.995 && f.eye[3] > 0.006 && pull > 0. {
            Some((NORMAL.0 + 0.48 * pull, NORMAL.1 + 0.24 * pull))
        } else {
            Some(NORMAL)
        };
    }
    // Abyss: fullscreen spatial portal during active opening/fall/braking/impact/recovery,
    // independent of glitch toggle; tight eye scissor at rest, sleep, or closed.
    if (4.5..5.5).contains(&id) {
        let active = f.shape[3] > 0.008 || f.shape[0] > 0.008 || f.clock[1].abs() > 0.008;
        return if f.clock[2] < 0.995 && f.eye[3] > 0.006 && active {
            None
        } else {
            Some(NORMAL)
        };
    }
    if !(f.effects[2] > 0.001 && f.clock[2] < 0.85) {
        return Some(NORMAL);
    }
    if (0.0..0.5).contains(&id) {
        // Original: unchanged
        if f.shape[3] > 0.12 && f.eye[3] > 0.08 {
            None
        } else {
            Some(NORMAL)
        }
    } else if (0.5..1.5).contains(&id) {
        // Crimson: fullscreen hellish speckles + VHS tears during active stress
        if f.shape[3] > 0.10 && f.eye[3] > 0.08 {
            None
        } else {
            Some(NORMAL)
        }
    } else if (1.5..2.5).contains(&id) {
        // Terminal: quiet CRT flow + radial terminal text ejection across screen
        None
    } else if (3.5..4.5).contains(&id) {
        // Corrupted: expanded bounded scissor in calm, fullscreen on click/burst/flying fragments
        if f.eye[3] <= 0.06 {
            Some(NORMAL)
        } else if f.shape[3] > 0.04 || f.clock[1] > 0.10 || has_particles {
            None
        } else {
            Some((0.96, 0.68))
        }
    } else {
        Some(NORMAL)
    }
}

#[cfg(test)]
mod fullscreen_effect_tests {
    use super::*;
    #[test]
    fn only_awake_enabled_classic_effects_expand_scissor() {
        let mut f = FrameUniforms::default();
        f.eye[3] = 1.;
        f.effects[2] = 0.3;
        // Original
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        f.shape[3] = 0.12;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        f.shape[3] = 0.8;
        assert_eq!(effect_scissor(&f, true, false), None);
        assert_eq!(effect_scissor(&f, false, false), Some((0.66, 0.44)));
        f.eye[3] = 0.08;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        f.eye[3] = 1.;
        f.clock[2] = 0.85;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        f.clock[2] = 0.;
        f.effects[2] = 0.;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        // Crimson
        f.effects[2] = 0.3;
        f.effects[3] = 1.;
        f.shape[3] = 0.;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        f.shape[3] = 0.11;
        assert_eq!(effect_scissor(&f, true, false), None);
        assert_eq!(effect_scissor(&f, false, false), Some((0.66, 0.44)));
        // Void: plasma alone is local, the lens opens progressively even with glitch off.
        f.effects[3] = 3.;
        f.effects[2] = 0.;
        f.clock[2] = 0.;
        f.clock[1] = 0.;
        f.eye[3] = 1.;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        f.clock[1] = 0.5;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66 + 0.24, 0.44 + 0.12)));
        assert_eq!(effect_scissor(&f, false, false), Some((0.66, 0.44)));
        f.clock[2] = 0.996;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        f.clock[1] = 0.;
        // Abyss: fullscreen during active portal/fall/braking/impact/recovery even with glitch off, normal at rest/sleep/closed
        f.effects[3] = 5.;
        f.clock[2] = 0.;
        f.clock[1] = 0.;
        f.eye[3] = 1.;
        f.shape[3] = 0.;
        f.shape[0] = 0.;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        f.shape[3] = 0.25;
        assert_eq!(effect_scissor(&f, true, false), None);
        assert_eq!(effect_scissor(&f, false, false), Some((0.66, 0.44)));
        f.shape[3] = 0.;
        f.shape[0] = 0.18;
        assert_eq!(effect_scissor(&f, true, false), None);
        f.shape[0] = 0.;
        f.clock[1] = -0.35;
        assert_eq!(effect_scissor(&f, true, false), None);
        f.clock[1] = 0.45;
        assert_eq!(effect_scissor(&f, true, false), None);
        f.eye[3] = 0.005;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        f.eye[3] = 1.;
        f.clock[2] = 0.996;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        // Corrupted: bounded expanded in calm, fullscreen on click/burst/particles, normal closed
        f.clock[2] = 0.;
        f.effects[2] = 0.3;
        f.effects[3] = 4.;
        f.shape[3] = 0.;
        f.clock[1] = 0.;
        assert_eq!(effect_scissor(&f, true, false), Some((0.96, 0.68)));
        assert_eq!(effect_scissor(&f, true, true), None);
        assert_eq!(effect_scissor(&f, false, false), Some((0.66, 0.44)));
        f.shape[3] = 0.08;
        assert_eq!(effect_scissor(&f, true, false), None);
        f.shape[3] = 0.;
        f.clock[1] = 0.12;
        assert_eq!(effect_scissor(&f, true, false), None);
        f.eye[3] = 0.05;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
        // Terminal
        f.eye[3] = 1.;
        f.effects[3] = 2.;
        f.shape[3] = 0.;
        assert_eq!(effect_scissor(&f, true, false), None);
        assert_eq!(effect_scissor(&f, false, false), Some((0.66, 0.44)));
        f.effects[2] = 0.;
        assert_eq!(effect_scissor(&f, true, false), Some((0.66, 0.44)));
    }
    #[test]
    #[ignore = "Hardware D3D11 proof of per-design scissor bounds"]
    fn native_per_design_effect_scissors() {
        let gpu = Gpu::new().expect("hardware D3D11");
        let (w, h) = (1920u32, 1080u32);
        let mut t = gpu.offscreen_target(w, h).unwrap();
        let exterior_lit = |bytes: &[u8], size: f32| -> usize {
            let s = size * (w.min(h) as f32);
            let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
            let (hx, hy) = (0.66 * s + 4., 0.44 * s + 4.);
            let mut count = 0usize;
            for y in 0..h as usize {
                let dy = (y as f32 + 0.5 - cy).abs();
                for x in 0..w as usize {
                    let dx = (x as f32 + 0.5 - cx).abs();
                    if dx > hx || dy > hy {
                        let i = (y * w as usize + x) * 4;
                        if bytes[i] > 0 || bytes[i + 1] > 0 || bytes[i + 2] > 0 {
                            count += 1;
                        }
                    }
                }
            }
            count
        };
        let make = |preset: u32, stress: f32, glitch: f32, strength: f32, sleep: f32, rgb: [f32; 3]| {
            FrameUniforms {
                screen: [w as f32, h as f32, 1. / w as f32, 1. / h as f32],
                eye: [0.5, 0.5, 0.72, 1.0],
                motion: [0., 0., 0.32, 0.],
                clock: [3.4, glitch, sleep, 1.0],
                color: [rgb[0], rgb[1], rgb[2], 0.6],
                effects: [0.5, 0.75, strength, preset as f32],
                shape: [stress, 0.65, 1.0, stress],
            }
        };
        let look = LookUniforms::default();
        // Crimson: calm=0 exterior, stress>0 exterior, glitch_off=0 exterior, sleep=0 exterior
        let c_calm = make(1, 0., 0., 0.75, 0., [1., 0.085, 0.095]);
        gpu.draw_with_look(&mut t, &c_calm, &look).unwrap();
        assert_eq!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72), 0, "Crimson calm leaked");
        let c_stress = make(1, 0.95, 0.95, 0.75, 0., [1., 0.085, 0.095]);
        gpu.draw_with_look(&mut t, &c_stress, &look).unwrap();
        assert!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72) > 50, "Crimson stress missing exterior");
        let c_off = make(1, 0.95, 0.95, 0.0, 0., [1., 0.085, 0.095]);
        gpu.draw_with_look(&mut t, &c_off, &look).unwrap();
        assert_eq!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72), 0, "Crimson glitch-off leaked");
        let c_sleep = make(1, 0.95, 0.95, 0.75, 1.0, [1., 0.085, 0.095]);
        gpu.draw_with_look(&mut t, &c_sleep, &look).unwrap();
        assert_eq!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72), 0, "Crimson sleep leaked");
        // Terminal stress ejects outside normal scissor
        let t_stress = make(2, 0.95, 0.95, 0.75, 0., [0.37, 0.95, 0.55]);
        gpu.draw_with_look(&mut t, &t_stress, &look).unwrap();
        assert!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72) > 100, "Terminal eject missing exterior");
        // Corrupted burst expands outside normal scissor; glitch-off stays exact black
        let k_stress = make(4, 0.95, 0.95, 0.75, 0., [0.97, 0.37, 0.42]);
        gpu.draw_with_look(&mut t, &k_stress, &look).unwrap();
        assert!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72) > 50, "Corrupted burst missing exterior");
        let k_off = make(4, 0.95, 0.95, 0.0, 0., [0.97, 0.37, 0.42]);
        gpu.draw_with_look(&mut t, &k_off, &look).unwrap();
        assert_eq!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72), 0, "Corrupted glitch-off leaked");
        // Void stays inside the usual eye box until the lens opens.
        let v_awake = make(3, 0.0, 0.0, 0.0, 0., [0.89, 0.87, 0.83]);
        gpu.draw_with_look(&mut t, &v_awake, &look).unwrap();
        assert_eq!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72), 0);
        let v_pull = make(3, 0.85, 0.9, 0.0, 0., [0.89, 0.87, 0.83]);
        gpu.draw_with_look(&mut t, &v_pull, &look).unwrap();
        let v_ext = exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72);
        assert!(v_ext > 100, "Void tide missing exterior (got {v_ext})");
        let v_sleep = make(3, 0.95, 0.0, 0.0, 1.0, [0.89, 0.87, 0.83]);
        gpu.draw_with_look(&mut t, &v_sleep, &look).unwrap();
        assert_eq!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72), 0, "Void sleep leaked");
        // Abyss fullscreen portal during plunge (no corner clipping); calm/sleep stay inside normal scissor
        let a_calm = make(5, 0.0, 0.0, 0.0, 0., [0.62, 0.41, 0.94]);
        gpu.draw_with_look(&mut t, &a_calm, &look).unwrap();
        assert_eq!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72), 0, "Abyss calm leaked");
        let a_full = make(5, 0.96, 0.0, 0.0, 0., [0.62, 0.41, 0.94]);
        gpu.draw_with_look(&mut t, &a_full, &look).unwrap();
        let a_bytes = gpu.read_rgba(&t).unwrap();
        let a_ext = exterior_lit(&a_bytes, 0.72);
        assert!(a_ext > 5000, "Abyss full immersion missing exterior (got {a_ext})");
        for (cx, cy) in [(4usize, 4usize), (w as usize - 5, 4), (4, h as usize - 5), (w as usize - 5, h as usize - 5)] {
            let i = (cy * w as usize + cx) * 4;
            assert!(a_bytes[i] > 0 || a_bytes[i + 1] > 0 || a_bytes[i + 2] > 0, "Abyss corner ({cx},{cy}) clipped black");
        }
        let a_sleep = make(5, 0.95, 0.0, 0.0, 1.0, [0.62, 0.41, 0.94]);
        gpu.draw_with_look(&mut t, &a_sleep, &look).unwrap();
        assert_eq!(exterior_lit(&gpu.read_rgba(&t).unwrap(), 0.72), 0, "Abyss sleep leaked");
    }
}

type R<T> = Result<T, String>;
fn err(e: windows::core::Error) -> String {
    e.to_string()
}
fn need<T>(x: Option<T>, name: &str) -> R<T> {
    x.ok_or_else(|| format!("D3D returned null {name}"))
}
#[path = "compiler.rs"]
mod compiler;

fn bytecode(d: Design) -> (&'static [u8], &'static [u8]) {
    macro_rules! stages {
        ($id:literal) => {
            (
                include_bytes!(concat!(env!("OUT_DIR"), "/", $id, ".vs")),
                include_bytes!(concat!(env!("OUT_DIR"), "/", $id, ".ps")),
            )
        };
    }
    match d.id {
        Some("lacuna") => stages!("lacuna"),
        Some("noctiluca") => stages!("noctiluca"),
        Some("rubric") => stages!("rubric"),
        _ => stages!("classic"),
    }
}
#[derive(Clone)]
struct Program {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    builtin_classic: bool,
}
impl Program {
    fn build(dev: &ID3D11Device, src: &[u8]) -> R<Self> {
        let (vs, ps) = compiler::compile_stages(src)?;
        Self::create(dev, (&vs, &ps), false)
    }
    fn create(dev: &ID3D11Device, (v, p): (&[u8], &[u8]), builtin_classic: bool) -> R<Self> {
        unsafe {
            let (mut vs, mut ps) = (None, None);
            dev.CreateVertexShader(v, None, Some(&mut vs))
                .map_err(err)?;
            dev.CreatePixelShader(p, None, Some(&mut ps)).map_err(err)?;
            Ok(Self {
                vs: need(vs, "vs")?,
                ps: need(ps, "ps")?,
                builtin_classic,
            })
        }
    }
    fn bind(&self, ctx: &ID3D11DeviceContext) {
        unsafe {
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetShader(&self.ps, None);
        }
    }
}
pub struct Gpu {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    factory: IDXGIFactory2,
    active: Program,
    bound_builtin_classic: Cell<bool>,
    builtins: Vec<(Option<&'static str>, Program)>,
    cb: ID3D11Buffer,
    look_cb: ID3D11Buffer,
    particle_cb: ID3D11Buffer,
    last_particle_active: Cell<bool>,
    last_particle_tag: Cell<u32>,
    last_look: Cell<Option<[[u32; 4]; 5]>>,
    rs: ID3D11RasterizerState,
}
pub struct Target {
    texture: ID3D11Texture2D,
    view: ID3D11RenderTargetView,
    chain: Option<IDXGISwapChain1>,
    width: u32,
    height: u32,
}
fn texture_desc(w: u32, h: u32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    }
}
impl Gpu {
    pub fn new() -> R<Self> {
        Self::new_with_warp(false)
    }
    pub fn new_with_warp(warp: bool) -> R<Self> {
        Self::create(None, warp)
    }
    pub fn from_hlsl(src: &[u8], warp: bool) -> R<Self> {
        Self::create(Some(src), warp)
    }
    fn create(src: Option<&[u8]>, warp: bool) -> R<Self> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(
                None,
                if warp {
                    D3D_DRIVER_TYPE_WARP
                } else {
                    D3D_DRIVER_TYPE_HARDWARE
                },
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )
            .map_err(err)?;
            let dev = need(dev, "device")?;
            let ctx = need(ctx, "context")?;
            let dx: IDXGIDevice = dev.cast().map_err(err)?;
            let factory = dx
                .GetAdapter()
                .map_err(err)?
                .GetParent::<IDXGIFactory2>()
                .map_err(err)?;
            let mut rs = None;
            let active = match src {
                Some(s) => Program::build(&dev, s)?,
                None => Program::create(&dev, bytecode(Design::ALL[0]), true)?,
            };
            let builtins = if src.is_none() {
                vec![(None, active.clone())]
            } else {
                vec![]
            };
            let constant_buffer = |bytes| -> R<ID3D11Buffer> {
                let mut buf = None;
                dev.CreateBuffer(
                    &D3D11_BUFFER_DESC {
                        ByteWidth: bytes,
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                        ..Default::default()
                    },
                    None,
                    Some(&mut buf),
                )
                .map_err(err)?;
                need(buf, "constant buffer")
            };
            let cb = constant_buffer(std::mem::size_of::<FrameUniforms>() as u32)?;
            let look_cb = constant_buffer(std::mem::size_of::<LookUniforms>() as u32)?;
            let particle_cb = constant_buffer(std::mem::size_of::<ParticleUniforms>() as u32)?;
            dev.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    DepthClipEnable: true.into(),
                    ScissorEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut rs),
            )
            .map_err(err)?;
            let g = Self {
                dev,
                ctx,
                factory,
                active,
                bound_builtin_classic: Cell::new(false),
                builtins,
                cb,
                look_cb,
                particle_cb,
                last_particle_active: Cell::new(true),
                last_particle_tag: Cell::new(0),
                last_look: Cell::new(None),
                rs: need(rs, "rs")?,
            };
            g.ctx
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            // The first preview may draw before a runtime layer supplies any slots.
            g.set_particles(&ParticleUniforms::default());
            g.bind_program(&g.active);
            g.ctx.RSSetState(&g.rs);
            // Bind once. V1/v2 packs ignore b2. Program switches affect shaders, not slots.
            let b = [
                Some(g.cb.clone()),
                Some(g.look_cb.clone()),
                Some(g.particle_cb.clone()),
            ];
            g.ctx.PSSetConstantBuffers(0, Some(&b));
            g.ctx.VSSetConstantBuffers(0, Some(&b));
            Ok(g)
        }
    }
    fn bind_program(&self, p: &Program) {
        p.bind(&self.ctx);
        self.bound_builtin_classic.set(p.builtin_classic);
    }
    fn program(&mut self, design: Design) -> R<Program> {
        if let Some((_, p)) = self.builtins.iter().find(|(id, _)| *id == design.id) {
            return Ok(p.clone());
        }
        let p = Program::create(&self.dev, bytecode(design), design.id.is_none())?;
        self.builtins.push((design.id, p.clone()));
        Ok(p)
    }
    pub fn select(&mut self, design: Option<Design>, local: Option<&[u8]>) -> R<()> {
        let next = match design {
            Some(d) => self.program(d)?,
            None => Program::build(&self.dev, local.ok_or("No shader source")?)?,
        };
        self.bind_program(&next);
        self.active = next;
        Ok(())
    }
    pub fn thumbnail(&mut self, d: Design, f: &FrameUniforms) -> R<Vec<u8>> {
        self.thumbnail_with_look(d, f, &LookUniforms::default())
    }
    pub fn thumbnail_with_look(
        &mut self,
        d: Design,
        f: &FrameUniforms,
        look: &LookUniforms,
    ) -> R<Vec<u8>> {
        let program = self.program(d)?;
        self.bind_program(&program);
        let pixels = self.offscreen_rgba_with_look(f, look);
        self.bind_program(&self.active);
        pixels
    }
    pub fn adapter_name(&self) -> String {
        unsafe {
            self.dev
                .cast::<IDXGIDevice>()
                .and_then(|d| d.GetAdapter())
                .and_then(|a| a.GetDesc())
                .map(|d| {
                    let n = d
                        .Description
                        .iter()
                        .position(|&x| x == 0)
                        .unwrap_or(d.Description.len());
                    String::from_utf16_lossy(&d.Description[..n])
                })
                .unwrap_or_else(|_| "Unknown DXGI adapter".into())
        }
    }
    fn check_size(w: u32, h: u32) -> R<()> {
        if w == 0 || h == 0 || w > 16384 || h > 16384 {
            Err(format!("Invalid target {w}x{h}"))
        } else {
            Ok(())
        }
    }
    unsafe fn make(
        &self,
        texture: ID3D11Texture2D,
        chain: Option<IDXGISwapChain1>,
        w: u32,
        h: u32,
    ) -> R<Target> {
        let mut view = None;
        self.dev
            .CreateRenderTargetView(&texture, None, Some(&mut view))
            .map_err(err)?;
        Ok(Target {
            texture,
            view: need(view, "RTV")?,
            chain,
            width: w,
            height: h,
        })
    }
    pub fn offscreen_target(&self, w: u32, h: u32) -> R<Target> {
        Self::check_size(w, h)?;
        unsafe {
            let mut t = None;
            self.dev
                .CreateTexture2D(&texture_desc(w, h), None, Some(&mut t))
                .map_err(err)?;
            self.make(need(t, "texture")?, None, w, h)
        }
    }
    pub fn target(&self, hwnd: isize, w: u32, h: u32) -> R<Target> {
        Self::check_size(w, h)?;
        unsafe {
            let hwnd = HWND(hwnd as *mut c_void);
            use windows::Win32::UI::WindowsAndMessaging::{
                GetWindowLongPtrW, GWL_EXSTYLE, WS_EX_LAYERED,
            };
            let layered = (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0) != 0;
            let d = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: if layered { 1 } else { 2 },
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: if layered {
                    DXGI_SWAP_EFFECT_DISCARD
                } else {
                    DXGI_SWAP_EFFECT_FLIP_DISCARD
                },
                AlphaMode: if layered {
                    DXGI_ALPHA_MODE_UNSPECIFIED
                } else {
                    DXGI_ALPHA_MODE_IGNORE
                },
                ..Default::default()
            };
            let chain = self
                .factory
                .CreateSwapChainForHwnd(&self.dev, hwnd, &d, None, None)
                .map_err(err)?;
            self.factory
                .MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES)
                .map_err(err)?;
            let t = chain.GetBuffer::<ID3D11Texture2D>(0).map_err(err)?;
            self.make(t, Some(chain), w, h)
        }
    }
    pub fn set_particles(&self, p: &ParticleUniforms) {
        let active = p.meta[0] > 0.5;
        let tag = p.meta[2].to_bits();
        // Bound-but-empty Terminal is distinct from an unbound legacy preview.
        if active || self.last_particle_active.get() || self.last_particle_tag.get() != tag {
            unsafe {
                self.ctx.UpdateSubresource(
                    &self.particle_cb,
                    0,
                    None,
                    (p as *const ParticleUniforms).cast(),
                    0,
                    0,
                );
            }
            self.last_particle_active.set(active);
            self.last_particle_tag.set(tag);
        }
    }
    pub fn draw(&self, t: &mut Target, f: &FrameUniforms) -> R<()> {
        self.draw_with_look(t, f, &LookUniforms::default())
    }
    pub fn draw_with_look(&self, t: &mut Target, f: &FrameUniforms, look: &LookUniforms) -> R<()> {
        self.submit_with_look(t, f, look).map(|_| ())
    }
    /// A busy nonblocking swapchain did not present. Keep the requested change pending.
    pub fn submit(&self, t: &mut Target, f: &FrameUniforms) -> R<windows::core::HRESULT> {
        self.submit_with_look(t, f, &LookUniforms::default())
    }
    pub fn submit_with_look(
        &self,
        t: &mut Target,
        f: &FrameUniforms,
        look: &LookUniforms,
    ) -> R<windows::core::HRESULT> {
        unsafe {
            let (w, h) = (t.width as f32, t.height as f32);
            let x = f.eye[0] * w;
            let y = f.eye[1] * h;
            let s = f.eye[2].max(0.) * w.min(h);
            let rect = match effect_scissor(
                f,
                self.bound_builtin_classic.get(),
                self.last_particle_active.get(),
            ) {
                None => RECT {
                    left: 0,
                    top: 0,
                    right: t.width as i32,
                    bottom: t.height as i32,
                },
                Some((hx, hy)) => {
                    let ix = hx * s + 4.;
                    let iy = hy * s + 4.;
                    RECT {
                        left: (x - ix).floor().clamp(0., w) as i32,
                        top: (y - iy).floor().clamp(0., h) as i32,
                        right: (x + ix).ceil().clamp(0., w) as i32,
                        bottom: (y + iy).ceil().clamp(0., h) as i32,
                    }
                }
            };
            self.ctx.ClearRenderTargetView(&t.view, &[0., 0., 0., 1.]);
            self.ctx
                .OMSetRenderTargets(Some(&[Some(t.view.clone())]), None);
            self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: w,
                Height: h,
                MaxDepth: 1.,
                ..Default::default()
            }]));
            self.ctx.RSSetScissorRects(Some(&[rect]));
            self.ctx
                .UpdateSubresource(&self.cb, 0, None, (f as *const FrameUniforms).cast(), 0, 0);
            let key = look_key(look);
            if self.last_look.get() != Some(key) {
                self.ctx.UpdateSubresource(
                    &self.look_cb,
                    0,
                    None,
                    (look as *const LookUniforms).cast(),
                    0,
                    0,
                );
                self.last_look.set(Some(key));
            }
            self.ctx.Draw(3, 0);
            // Release backbuffer and avoid deferred destruction across display reconfiguration.
            self.ctx.OMSetRenderTargets(None, None);
            if let Some(chain) = &t.chain {
                let hr = chain.Present(0, DXGI_PRESENT_DO_NOT_WAIT);
                if hr != DXGI_ERROR_WAS_STILL_DRAWING {
                    hr.ok().map_err(err)?;
                }
                return Ok(hr);
            }
            Ok(windows::core::HRESULT(0))
        }
    }
    /// Explicit, synchronous GPU fence/readback; not used in the live animation loop.
    pub fn read_rgba(&self, t: &Target) -> R<Vec<u8>> {
        unsafe {
            let mut d = texture_desc(t.width, t.height);
            d.Usage = D3D11_USAGE_STAGING;
            d.BindFlags = 0;
            d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut stage = None;
            self.dev
                .CreateTexture2D(&d, None, Some(&mut stage))
                .map_err(err)?;
            let stage = need(stage, "staging")?;
            self.ctx.CopyResource(&stage, &t.texture);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(&stage, 0, D3D11_MAP_READ, 0, Some(&mut m))
                .map_err(err)?;
            let row = (t.width as usize) * 4;
            let mut out = Vec::with_capacity(row * t.height as usize);
            for y in 0..t.height as usize {
                out.extend_from_slice(slice::from_raw_parts(
                    m.pData.cast::<u8>().add(y * m.RowPitch as usize),
                    row,
                ));
            }
            self.ctx.Unmap(&stage, 0);
            Ok(out)
        }
    }
    pub fn offscreen_rgba(&self, f: &FrameUniforms) -> R<Vec<u8>> {
        self.offscreen_rgba_with_look(f, &LookUniforms::default())
    }
    pub fn offscreen_rgba_with_look(&self, f: &FrameUniforms, look: &LookUniforms) -> R<Vec<u8>> {
        let mut t = self.offscreen_target(f.screen[0] as u32, f.screen[1] as u32)?;
        self.draw_with_look(&mut t, f, look)?;
        self.read_rgba(&t)
    }
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            self.ctx.ClearState();
            self.ctx.Flush();
        }
    }
}
