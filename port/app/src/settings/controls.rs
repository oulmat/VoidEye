use eframe::egui;
use voideye_core::contracts::{
    i18n::{tr, TextId as T},
    Config, MaterialMode, MaterialSettings, Preset,
};

fn slider(ui: &mut egui::Ui, id: T, v: &mut f32, range: std::ops::RangeInclusive<f32>) {
    ui.add(egui::Slider::new(v, range).text(tr(id)));
}
fn toggle(ui: &mut egui::Ui, id: T, v: &mut bool) {
    ui.checkbox(v, tr(id));
}
pub fn optics(ui: &mut egui::Ui, c: &mut Config) {
    ui.heading(tr(T::SectionOptics));
    slider(ui, T::EyeSize, &mut c.size, 0.12..=1.6);
    slider(ui, T::Pupil, &mut c.pupil_size, 0.05..=0.95);
    ui.horizontal(|ui| {
        ui.color_edit_button_rgb(&mut c.color);
        ui.label(tr(T::ColorHex));
    });
    slider(ui, T::PositionX, &mut c.position[0], 0.0..=1.0);
    slider(ui, T::PositionY, &mut c.position[1], 0.0..=1.0);
    slider(ui, T::Depth, &mut c.depth_strength, 0.0..=1.0);
    slider(ui, T::TiltHorizontal, &mut c.depth_yaw, 0.0..=55.0);
    slider(ui, T::TiltVertical, &mut c.depth_pitch, 0.0..=45.0);
    ui.separator();
    slider(ui, T::Glow, &mut c.glow, 0.0..=1.0);
    slider(ui, T::Noise, &mut c.noise, 0.0..=1.0);
    slider(ui, T::Density, &mut c.density, 0.0..=1.0);
    slider(ui, T::GlitchStrength, &mut c.glitch, 0.0..=1.0);
}
fn mode_box(ui: &mut egui::Ui, id: T, current: &mut MaterialMode, accent: bool) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(if accent && *current == MaterialMode::Native {
            tr(T::NoAccent)
        } else {
            current.name()
        })
        .show_ui(ui, |ui| {
            for m in MaterialMode::ALL {
                ui.selectable_value(
                    current,
                    m,
                    if accent && m == MaterialMode::Native {
                        tr(T::NoAccent)
                    } else {
                        m.name()
                    },
                );
            }
        });
}
pub fn texture(ui: &mut egui::Ui, m: &mut MaterialSettings) {
    ui.heading(tr(T::TabTexture));
    ui.horizontal(|ui| {
        mode_box(ui, T::Pattern, &mut m.mode, false);
        ui.label(tr(T::Pattern));
    });
    ui.horizontal(|ui| {
        mode_box(ui, T::AccentLayer, &mut m.accent, true);
        ui.label(tr(T::AccentLayer));
    });
    slider(ui, T::GridSpacing, &mut m.scale, 2.0..=64.0);
    slider(ui, T::Density, &mut m.density, 0.0..=1.0);
    slider(ui, T::StrokeWidth, &mut m.stroke, 0.05..=0.95);
    slider(ui, T::Angle, &mut m.angle, -180.0..=180.0);
    slider(ui, T::Contrast, &mut m.contrast, 0.0..=2.0);
    slider(ui, T::Blend, &mut m.mix, 0.0..=1.0);
    ui.horizontal(|ui| {
        ui.color_edit_button_rgb(&mut m.tint);
        ui.label(tr(T::TintHex));
    });
    slider(ui, T::TintMix, &mut m.tint_mix, 0.0..=1.0);
    slider(ui, T::PatternAnimation, &mut m.animation, 0.0..=1.0);
    toggle(ui, T::PatternFollowsEye, &mut m.surface_locked);
    ui.separator();
    ui.label(tr(T::SectionRegions));
    ui.horizontal_wrapped(|ui| {
        for (index, id) in [
            T::RegionIris,
            T::RegionSclera,
            T::RegionEyelids,
            T::RegionPupilRim,
            T::RegionHighlights,
        ]
        .into_iter()
        .enumerate()
        {
            let flag = 1 << index;
            let mut on = (m.regions & flag) != 0;
            if ui.checkbox(&mut on, tr(id)).changed() {
                if on {
                    m.regions |= flag;
                } else {
                    m.regions &= !flag;
                }
            }
        }
    });
}
pub fn motion(ui: &mut egui::Ui, c: &mut Config) {
    ui.heading(tr(T::SectionMotion));
    toggle(ui, T::FollowCursor, &mut c.cursor_reaction);
    slider(ui, T::TrackingSpeed, &mut c.tracking_speed, 0.1..=3.0);
    slider(ui, T::Inertia, &mut c.inertia, 0.0..=1.0);
    toggle(ui, T::MicroMovements, &mut c.enable_micro);
    toggle(ui, T::Deformation, &mut c.enable_deformation);
    if c.preset != Preset::Void || c.eye_pack.is_some() {
        toggle(ui, T::Blinking, &mut c.enable_blink);
        if c.enable_blink {
            slider(ui, T::BlinkRate, &mut c.blink_frequency, 0.15..=3.0);
        }
    }
    toggle(ui, T::Glitch, &mut c.enable_glitch);
    ui.separator();
    toggle(ui, T::ReactLeftClick, &mut c.react_clicks);
    if c.react_clicks {
        slider(ui, T::Sensitivity, &mut c.click_sensitivity, 0.2..=2.0);
        slider(ui, T::PupilContraction, &mut c.click_contraction, 0.0..=1.0);
        slider(ui, T::Shake, &mut c.click_shake, 0.0..=1.0);
        if !(matches!(c.preset, Preset::Abyss | Preset::Void)
            || matches!(c.eye_pack.as_deref(), Some("lacuna" | "rubric")))
        {
            slider(ui, T::ClickGlitch, &mut c.click_glitch, 0.0..=1.0);
        }
        slider(ui, T::ClickRecovery, &mut c.click_recovery, 0.3..=3.0);
    }
    ui.separator();
    toggle(ui, T::IdleAnimation, &mut c.idle_life);
    if c.idle_life {
        slider(ui, T::PulseStrength, &mut c.idle_intensity, 0.0..=1.0);
        slider(ui, T::PulseRate, &mut c.idle_rate, 0.25..=3.0);
        if c.preset == Preset::Original && c.eye_pack.is_none() {
            toggle(ui, T::IdleAggression, &mut c.spontaneous_anger);
        }
    }
    toggle(ui, T::SleepWhenIdle, &mut c.sleep_enabled);
    if c.sleep_enabled {
        slider(ui, T::SleepDelay, &mut c.sleep_delay_s, 10.0..=3600.0);
    }
}
