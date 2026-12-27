//! Shared types. Coordinate edits with root.
use serde::{Deserialize, Serialize};
#[path = "i18n.rs"]
pub mod i18n;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[serde(rename = "ru")]
    Russian,
    #[default]
    #[serde(rename = "en", other)]
    English,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Preset {
    #[default]
    Original = 0,
    Crimson = 1,
    Terminal = 2,
    Void = 3,
    Corrupted = 4,
    Abyss = 5,
}
impl Preset {
    pub const ALL: [Self; 6] = [
        Self::Original,
        Self::Crimson,
        Self::Terminal,
        Self::Void,
        Self::Corrupted,
        Self::Abyss,
    ];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Crimson => "Crimson",
            Self::Terminal => "Terminal",
            Self::Void => "Void",
            Self::Corrupted => "Corrupted",
            Self::Abyss => "Abyss",
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerformanceMode {
    Eco,
    #[default]
    Balanced,
    High,
    Adaptive,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: Language,
    pub material: MaterialSettings,
    pub depth_strength: f32,
    pub depth_yaw: f32,
    pub depth_pitch: f32,
    pub idle_life: bool,
    pub spontaneous_anger: bool,
    pub idle_intensity: f32,
    pub idle_rate: f32,
    pub sleep_delay_s: f32,
    pub react_clicks: bool,
    pub click_sensitivity: f32,
    pub click_contraction: f32,
    pub click_shake: f32,
    pub click_glitch: f32,
    pub click_recovery: f32,
    pub preset: Preset,
    pub eye_pack: Option<String>,
    pub color: [f32; 3],
    pub size: f32,
    pub position: [f32; 2],
    pub pupil_size: f32,
    pub tracking_speed: f32,
    pub inertia: f32,
    pub glow: f32,
    pub noise: f32,
    pub density: f32,
    pub glitch: f32,
    pub blink_frequency: f32,
    pub sleep_enabled: bool,
    pub cursor_reaction: bool,
    pub monitors: Vec<String>,
    pub fps_limit: u32,
    pub quality: f32,
    pub autostart: bool,
    pub gaming_mode: bool,
    pub performance_mode: PerformanceMode,
    pub enable_blink: bool,
    pub enable_deformation: bool,
    pub enable_micro: bool,
    pub enable_glitch: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            language: Language::default(),
            material: MaterialSettings::default(),
            depth_strength: 0.95,
            depth_yaw: 38.,
            depth_pitch: 26.,
            idle_life: true,
            spontaneous_anger: true,
            idle_intensity: 0.65,
            idle_rate: 1.,
            sleep_delay_s: 180.,
            react_clicks: true,
            click_sensitivity: 1.,
            click_contraction: 1.,
            click_shake: 0.72,
            click_glitch: 0.8,
            click_recovery: 1.,
            preset: Preset::Original,
            eye_pack: None,
            color: [0.9, 0.12, 0.10],
            size: 0.72,
            position: [0.5, 0.5],
            pupil_size: 0.32,
            tracking_speed: 1.0,
            inertia: 0.65,
            glow: 0.6,
            noise: 0.5,
            density: 0.75,
            glitch: 0.25,
            blink_frequency: 1.0,
            sleep_enabled: true,
            cursor_reaction: true,
            monitors: vec![],
            fps_limit: 60,
            quality: 1.0,
            autostart: false,
            gaming_mode: true,
            performance_mode: PerformanceMode::Balanced,
            enable_blink: true,
            enable_deformation: true,
            enable_micro: true,
            enable_glitch: true,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorInfo {
    pub id: String,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub dpi: u32,
    pub primary: bool,
}
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
/// shape.w = click stress 0..1. The preceding 27 floats retain their v1 meaning.
pub struct FrameUniforms {
    pub screen: [f32; 4],
    pub eye: [f32; 4],
    pub motion: [f32; 4],
    pub clock: [f32; 4],
    pub color: [f32; 4],
    pub effects: [f32; 4],
    pub shape: [f32; 4],
}
#[derive(Clone, Debug)]
pub enum UiCommand {
    Apply(Config),
    SetLanguage(Language),
    Reset,
    PauseToggle,
    Exit,
    ShowSettings,
    ToggleGaming,
    SelectDesign(Design),
    SavePreset(String),
    LoadPreset(String),
    ShowPerformance,
    SelectEyePack(Option<String>),
    ResetMaterial,
    ResetCurrentLook,
    CopyMaterialTo(String),
    ReloadEyePacks,
    OpenEyeFolder,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct PerfSnapshot {
    pub fps: f32,
    pub frame_ms: f32,
    pub cpu_percent: f32,
    pub memory_mb: f32,
    pub active_monitors: u32,
    pub paused_monitors: u32,
}
#[derive(Clone, Copy, Debug)]
pub enum DesktopEvent {
    DisplayChanged,
    ShellRestarted,
    PowerSuspend,
    PowerResume,
    MonitorPower(bool),
    SessionLock(bool),
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EyePackInfo {
    pub id: String,
    pub name: String,
    pub material_abi: u32,
}

/// Keep the serialized behavior preset and the old pack ID independent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Design {
    pub preset: Preset,
    pub id: Option<&'static str>,
    pub name: &'static str,
}
impl Design {
    const fn classic(preset: Preset) -> Self {
        Self {
            preset,
            id: None,
            name: preset.name(),
        }
    }
    const fn embedded(id: &'static str, name: &'static str) -> Self {
        Self {
            preset: Preset::Original,
            id: Some(id),
            name,
        }
    }
    pub const ALL: [Self; 9] = [
        Self::classic(Preset::ALL[0]),
        Self::classic(Preset::ALL[1]),
        Self::classic(Preset::ALL[2]),
        Self::classic(Preset::ALL[3]),
        Self::classic(Preset::ALL[4]),
        Self::classic(Preset::ALL[5]),
        Self::embedded("lacuna", "Lacuna / Carbon"),
        Self::embedded("noctiluca", "Noctiluca / Night Lace"),
        Self::embedded("rubric", "Rubric / Vermilion Seal"),
    ];
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|d| d.id.is_some_and(|s| s.eq_ignore_ascii_case(id)))
    }
    pub fn selected(c: &Config) -> Option<Self> {
        match &c.eye_pack {
            Some(id) => Self::from_id(id),
            None => Some(Self::classic(c.preset)),
        }
    }
}


/// Procedural material layer. Native (0) means the authored surface, not a filter.
#[repr(u32)]
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
pub enum MaterialMode {
    #[default] Native=0, Ascii=1, Braille=2, DotMatrix=3, Stripes=4, Hatch=5,
    Pixel=6, Halftone=7, Contour=8, Scanlines=9,
}
impl MaterialMode {
    pub const ALL:[Self;10]=[Self::Native,Self::Ascii,Self::Braille,Self::DotMatrix,Self::Stripes,Self::Hatch,Self::Pixel,Self::Halftone,Self::Contour,Self::Scanlines];
    pub fn name(self) -> &'static str {
        use i18n::TextId;
        i18n::tr(match self {
            Self::Native => TextId::MaterialNative,
            Self::Ascii => TextId::MaterialAscii,
            Self::Braille => TextId::MaterialBraille,
            Self::DotMatrix => TextId::MaterialDotMatrix,
            Self::Stripes => TextId::MaterialStripes,
            Self::Hatch => TextId::MaterialHatch,
            Self::Pixel => TextId::MaterialPixel,
            Self::Halftone => TextId::MaterialHalftone,
            Self::Contour => TextId::MaterialContour,
            Self::Scanlines => TextId::MaterialScanlines,
        })
    }
}
/// Regions: iris=1, sclera=2, lids=4, pupil rim=8, glint=16.
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct MaterialSettings {
    pub mode:MaterialMode, pub accent:MaterialMode, pub scale:f32, pub density:f32,
    pub stroke:f32, pub angle:f32, pub contrast:f32, pub mix:f32,
    pub tint:[f32;3], pub tint_mix:f32, pub animation:f32, pub surface_locked:bool, pub regions:u32,
}
impl Default for MaterialSettings { fn default()->Self { Self { mode:MaterialMode::Native,accent:MaterialMode::Native,scale:7.,density:0.75,stroke:0.45,angle:35.,contrast:1.,mix:1.,tint:[1.,1.,1.],tint_mix:0.,animation:0.25,surface_locked:true,regions:7 } } }
/// Optional shader ABI b1: five float4s, 80 bytes. b0 remains the unchanged 112-byte v1 ABI.
#[repr(C,align(16))]
#[derive(Clone,Copy,Debug)]
pub struct LookUniforms {pub material0:[f32;4],pub material1:[f32;4],pub material2:[f32;4],pub material3:[f32;4],pub geometry:[f32;4]}
impl LookUniforms {
    pub fn from_config(c:&Config)->Self {
        let m=&c.material;
        Self { material0:[m.mode as u32 as f32,m.accent as u32 as f32,m.scale,m.density],
            material1:[m.stroke,m.angle.to_radians(),m.contrast,m.mix],
            material2:[m.tint[0],m.tint[1],m.tint[2],m.tint_mix],
            material3:[m.animation,if m.surface_locked {1.} else {0.},m.regions as f32,0.],
            geometry:[c.depth_strength,c.depth_yaw.to_radians(),c.depth_pitch.to_radians(),c.idle_intensity] }
    }
}
impl Default for LookUniforms { fn default()->Self { Self::from_config(&Config::default()) } }
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub enum PreviewPose {#[default] Center, Side, Idle, Stress}
impl Config {
    /// Only the authored Original has the screen-wide stress effect. Mouse
    /// activity may still be observed to cancel it when real click reaction
    /// is switched off.
    pub fn spontaneous_anger_enabled(&self) -> bool {
        self.spontaneous_anger && self.idle_life && self.enable_glitch
            && self.preset == Preset::Original && self.eye_pack.is_none()
    }
    pub fn design_key(&self)->String {
        match self.eye_pack.as_deref() {Some(id) if Design::from_id(id).is_some()=>format!("builtin:{}",id.to_ascii_lowercase()),
            Some(id)=>format!("pack:{}",id.to_ascii_lowercase()),None=>format!("builtin:{}",self.preset.name().to_ascii_lowercase())}
    }
}
