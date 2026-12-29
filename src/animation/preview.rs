//! Settings, eye cards and QA previews share the same animation and material data.
use super::{seed, Animation};
use crate::contracts::{Config, FrameUniforms, LookUniforms, MonitorInfo, PreviewPose};
use crate::input::Sample;

pub fn look_for(c: &Config, abi: u32, animation: Option<&Animation>) -> LookUniforms {
    let mut look = LookUniforms::from_config(c);
    if abi < 2 {
        // Old packs are authored-only. Do not opt them into undocumented
        // material/depth data merely because a different eye was customized.
        look = LookUniforms::default();
        look.geometry = [0.; 4];
    } else if let Some(a) = animation {
        look.geometry[3] = a.idle_visual();
        look.material3[3] = a.material3_aux(c);
    } else {
        look.geometry[3] = 0.;
    }
    look
}

/// Shared by the settings renderer and isolated UI probe. This is a fixed
/// requested snapshot, not a render loop or desktop cursor read.
pub fn settings_frame_for(
    config: &Config,
    pose: PreviewPose,
    width: u32,
    height: u32,
    material_abi: u32,
) -> (FrameUniforms, LookUniforms) {
    let mut c = config.clone();
    crate::config::validate(&mut c);
    let (frame, animation) = pose_frame(&c, pose, width, height);
    (frame, look_for(&c, material_abi, Some(&animation)))
}

pub fn pose_frame(
    config: &Config,
    pose: PreviewPose,
    width: u32,
    height: u32,
) -> (FrameUniforms, Animation) {
    let mut c = config.clone();
    crate::config::validate(&mut c);
    let monitor = MonitorInfo {
        id: "settings-thumbnail".into(),
        left: 0,
        top: 0,
        width,
        height,
        refresh_hz: 60,
        dpi: 96,
        primary: true,
    };
    let (offset, idle, stress, seconds) = match pose {
        PreviewPose::Center => ([0., 0.], 0, 0., 1.),
        PreviewPose::Side => ([0.48, -0.22], 0, 0., 1.),
        PreviewPose::Idle => ([0., 0.], 12, 0., 6.),
        PreviewPose::Stress => ([0.17, -0.08], 0, 1., 1.),
    };
    let mouse = Sample {
        xy: [
            (width as f32 * (c.position[0] + offset[0])) as i32,
            (height as f32 * (c.position[1] + offset[1])) as i32,
        ],
        speed: 0.,
        idle: std::time::Duration::from_secs(idle),
        known: true,
        stress,
        click_pulse: crate::input::ClickPulse { serial: u64::from(stress > 0.), age_ms: (stress > 0.).then_some(0) },
    };
    let mut anim = Animation::new(seed("settings-thumbnail"));
    // Ignore blinking in the requested preview so an idle thumbnail doesn't
    // accidentally show a shutter. The real runtime keeps the user toggle.
    c.enable_blink = false;
    if pose == PreviewPose::Idle {
        c.sleep_enabled = false;
    }
    let mut frame = anim.frame(&monitor, &c, mouse, 0., c.quality);
    for _ in 0..(seconds * 30.) as usize {
        frame = anim.frame(&monitor, &c, mouse, 1. / 30., c.quality);
    }
    (frame, anim)
}

pub fn card_frame(d: crate::contracts::Design) -> FrameUniforms {
    let mut c = Config::default();
    crate::config::design(&mut c, d);
    card_frame_for(&c)
}
pub fn card_frame_for(c: &Config) -> FrameUniforms {
    let mut c = c.clone();
    c.position = [0.5, 0.5];
    c.size = 1.42;
    c.enable_micro = false;
    let m = MonitorInfo {
        id: String::new(),
        left: 0,
        top: 0,
        width: 384,
        height: 192,
        refresh_hz: 60,
        dpi: 96,
        primary: true,
    };
    let mouse = Sample {
        xy: [192, 96],
        speed: 0.,
        known: true,
        stress: 0.,
        click_pulse: crate::input::ClickPulse::default(),
        idle: std::time::Duration::ZERO,
    };
    Animation::new(seed("catalog")).frame(&m, &c, mouse, 1., 1.)
}
