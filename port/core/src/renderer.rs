//! CPU mirror of the unchanged native b2 buffer; no GPU handles.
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

const _: () = {
    use crate::contracts::{FrameUniforms, LookUniforms};
    use std::mem::{align_of, offset_of, size_of};
    assert!(size_of::<FrameUniforms>() == 112 && align_of::<FrameUniforms>() == 16);
    assert!(size_of::<LookUniforms>() == 80 && align_of::<LookUniforms>() == 16);
    assert!(size_of::<ParticleUniforms>() == 64544 && align_of::<ParticleUniforms>() == 16);
    assert!(offset_of!(ParticleUniforms, bounds) == 16);
    assert!(offset_of!(ParticleUniforms, slots) == 32);
    assert!(offset_of!(ParticleUniforms, birth) == 22560);
    assert!(offset_of!(ParticleUniforms, heads) == 45088);
    assert!(offset_of!(ParticleUniforms, links) == 53280);
};
