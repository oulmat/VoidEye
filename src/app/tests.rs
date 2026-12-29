use super::{
    packs::ActivePack,
    preview::{SettingsPreview, PREVIEW_DEBOUNCE, PREVIEW_SIZE},
    surfaces::{render_layers, Layer},
    timing::ms_until,
};
use crate::{
    animation::{look_for, Animation},
    config,
    contracts::{Config, MonitorInfo, PreviewPose, UiCommand},
    eye_packs::Packs,
    performance::PerformanceController,
    renderer::Gpu,
    ui::Ui,
};
use std::time::{Duration, Instant};

fn settings_frame(
    config: &Config,
    pose: PreviewPose,
) -> (crate::contracts::FrameUniforms, Animation) {
    crate::animation::pose_frame(config, pose, PREVIEW_SIZE.0, PREVIEW_SIZE.1)
}

#[test]
#[ignore = "explicit offscreen D3D11 test, no windows, tray or registry writes"]
fn native_pack_reload_and_fallback() {
    use crate::contracts::FrameUniforms;
    use std::fs;
    let base = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("native-pack-{}", std::process::id()));
    let dir = base.join("eyes").join("local");
    fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("manifest.json");
    let file = dir.join("eye.hlsl");
    fs::write(
        &manifest,
        br#"{"version":1,"name":"Local QA","shader":"eye.hlsl"}"#,
    )
    .unwrap();
    let vs="float4 VSMain(uint id:SV_VertexID):SV_Position {float2 p=float2((id<<1)&2,id&2);return float4(p*float2(2,-2)+float2(-1,1),0,1);}";
    fn center(g: &Gpu) -> [u8; 3] {
        let mut t = g.offscreen_target(64, 64).unwrap();
        let f = FrameUniforms {
            screen: [64., 64., 1. / 64., 1. / 64.],
            eye: [0.5, 0.5, 1., 1.],
            ..Default::default()
        };
        g.draw(&mut t, &f).unwrap();
        let bytes = g.read_rgba(&t).unwrap();
        let i = (32 * 64 + 32) * 4;
        bytes[i..i + 3].try_into().unwrap()
    }
    let mut active = ActivePack {
        id: None,
        source: None,
        material_abi: 2,
    };
    let packs = Packs::new(base.clone());
    let mut sel = Some("local".to_owned());
    let mut gpu = None;

    fs::write(
        &file,
        format!("{vs} float4 PSMain():SV_Target {{ return float4(1,0,0,1); }}"),
    )
    .unwrap();
    assert!(active.select(&packs, &mut sel, &mut gpu, |msg| panic!("{msg}")));
    assert_eq!(center(gpu.as_ref().unwrap()), [255, 0, 0]);
    fs::write(
        &file,
        format!("{vs} float4 PSMain():SV_Target {{ return float4(0,1,0,1); }}"),
    )
    .unwrap();
    assert!(active.select(&packs, &mut sel, &mut gpu, |msg| panic!("{msg}")));
    assert_eq!(center(gpu.as_ref().unwrap()), [0, 255, 0]);
    fs::write(&file, "int incomplete = ;").unwrap();
    let mut notice = String::new();
    assert!(!active.select(&packs, &mut sel, &mut gpu, |s| notice = s.to_owned()));
    assert_eq!(sel.as_deref(), Some("local"));
    assert_eq!(active.id, sel);
    assert!(!notice.is_empty());
    assert_eq!(center(gpu.as_ref().unwrap()), [0, 255, 0]);
    assert_eq!(center(&active.restore().unwrap()), [0, 255, 0]);
    sel = None;
    assert!(active.select(&packs, &mut sel, &mut gpu, |s| panic!("{s}")));
    assert_ne!(center(gpu.as_ref().unwrap()), [0, 255, 0]);
    fs::remove_file(file).unwrap();
    fs::remove_file(manifest).unwrap();
    fs::remove_dir(dir).unwrap();
    fs::remove_dir(base.join("eyes")).unwrap();
    fs::remove_dir(base).unwrap();
}
#[test]
#[ignore = "D3D11 and native settings on an unswitched test desktop"]
fn native_catalog_focus_and_refresh() {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    let _desktop = unsafe { crate::ui::probe::Isolated::new().unwrap() };
    let mut c = Config {
        fps_limit: 1,
        ..Default::default()
    };
    let monitors = [0, 1].map(|i| MonitorInfo {
        id: i.to_string(),
        width: 640,
        height: 360,
        left: -640 * i,
        top: 0,
        dpi: 96,
        primary: i == 0,
        refresh_hz: if i == 0 { 165 } else { 144 },
    });
    let mut ui = Ui::isolated(&c, &monitors);
    ui.click_sample(true, &c).unwrap();
    let click = ui.click_sample(false, &c).unwrap();
    assert_eq!((click.0, click.1), (false, 0.));
    assert!(click.2.age_ms.is_none());
    let mut perf = PerformanceController::new();
    perf.sync_monitors(&monitors);
    let mut gpu = Some(Gpu::new().unwrap());
    let mut layers = monitors
        .iter()
        .map(|m| Layer {
            monitor: m.clone(),
            anim: Animation::new(1),
            last: None,
            edited: None,
            repaint_pending: true,
            occlusion_repaint_sent: false,
            target: gpu
                .as_ref()
                .unwrap()
                .offscreen_target(m.width, m.height)
                .unwrap(),
        })
        .collect::<Vec<_>>();
    let mut active = ActivePack {
        id: None,
        source: None,
        material_abi: 2,
    };
    let packs = Packs::new(
        std::env::current_dir()
            .unwrap()
            .join("target/no-external-eyes"),
    );
    let mut seen = vec![];
    let now = Instant::now();
    let mut records = vec![];
    for i in [6, 1, 7, 2, 8, 3, 4, 5, 0] {
        let focus = ui.press_card(i);
        let commands = ui.take_commands();
        let [UiCommand::SelectDesign(d)] = commands.as_slice() else {
            panic!("expected exactly one selection")
        };
        let old = c.clone();
        config::design(&mut c, *d);
        if old.eye_pack != c.eye_pack {
            assert!(active.select(&packs, &mut c.eye_pack, &mut gpu, |e| panic!("{e}")));
        }
        perf.request_refresh();
        ui.sync(&c, &monitors, false, &[]);
        perf.poll(now, true, false);
        for l in &mut layers {
            l.edited = Some(now);
            l.repaint_pending = true;
        }
        render_layers(
            &mut layers,
            &[],
            &mut perf,
            gpu.as_ref(),
            now,
            &c,
            active.material_abi,
            None,
            false,
            &ui,
            true,
            &mut records,
        )
        .unwrap();
        assert_eq!(records.len(), 2);
        assert!(layers.iter().all(|l| !l.repaint_pending));
        records.clear();
        assert_eq!(unsafe { GetFocus() }, focus);
        let frames = layers
            .iter()
            .map(|l| gpu.as_ref().unwrap().read_rgba(&l.target).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(frames[0], frames[1]);
        assert!(!seen.contains(&frames[0]));
        seen.push(frames[0].clone());
        perf.request_refresh();
        for l in &mut layers {
            l.edited = Some(now);
            l.repaint_pending = true;
        }
        render_layers(
            &mut layers,
            &[],
            &mut perf,
            gpu.as_ref(),
            now,
            &c,
            active.material_abi,
            None,
            true,
            &ui,
            true,
            &mut records,
        )
        .unwrap();
        assert!(
            records.is_empty()
                && layers
                    .iter()
                    .all(|l| l.last.is_none() && l.edited.is_some() && l.repaint_pending)
        );
    }
}
#[test]
fn settings_preview_debounce_latest_only() {
    let mut p = SettingsPreview::default();
    let n = Instant::now();
    let c = Config::default();
    p.queue(c.clone(), PreviewPose::Center, n);
    let mut next = c.clone();
    next.size = 0.42;
    let later = n + Duration::from_millis(120);
    p.queue(next.clone(), PreviewPose::Stress, later);
    assert!(p.take_if_due(n + PREVIEW_DEBOUNCE).is_none());
    assert_eq!(
        p.take_if_due(later + PREVIEW_DEBOUNCE),
        Some((next, PreviewPose::Stress))
    );
    assert!(p.take_if_due(n + Duration::from_secs(3)).is_none());
    p.queue(c, PreviewPose::Idle, n);
    p.clear();
    assert!(p.deadline().is_none());
}
#[test]
fn preview_poses_and_legacy_material_mode() {
    let c = Config {
        material: crate::contracts::MaterialSettings {
            mode: crate::contracts::MaterialMode::Braille,
            ..Default::default()
        },
        ..Default::default()
    };
    let (center, _) = settings_frame(&c, PreviewPose::Center);
    let (side, _) = settings_frame(&c, PreviewPose::Side);
    let (idle, a) = settings_frame(&c, PreviewPose::Idle);
    let (stress, _) = settings_frame(&c, PreviewPose::Stress);
    assert!(center.motion[0].abs() < 0.05 && center.motion[1].abs() < 0.05);
    assert!(side.motion[0] > 0.5 && side.motion[1] < -0.2);
    assert!(idle.eye[3] > 0.99 && a.idle_visual() > 0.5);
    assert!(stress.shape[3] > 0.99 && stress.motion[2] < center.motion[2] * 0.5);
    assert_eq!(look_for(&c, 2, Some(&a)).material0[0], 2.);
    assert_eq!(look_for(&c, 1, None).material0[0], 0.);
}
#[test]
#[ignore = "explicit hardware offscreen thumbnail test, no windows or tray"]
fn native_settings_preview_real_frame() {
    let g = Gpu::new().unwrap();
    let pack = ActivePack {
        id: None,
        source: None,
        material_abi: 2,
    };
    let mut preview = SettingsPreview::default();
    let c = Config::default();
    let image = preview
        .render(&c, PreviewPose::Center, &pack, Some(&g))
        .unwrap();
    let (frame, anim) = settings_frame(&c, PreviewPose::Center);
    assert_eq!(
        image,
        g.offscreen_rgba_with_look(&frame, &look_for(&c, 2, Some(&anim)))
            .unwrap()
    );
    assert!(image
        .chunks_exact(4)
        .any(|p| p[..3].iter().any(|&v| v > 64)));
    let mut next = c;
    config::preset(&mut next, crate::contracts::Preset::Terminal);
    next.size = 0.5;
    let adjusted = preview
        .render(&next, PreviewPose::Center, &pack, Some(&g))
        .unwrap();
    assert_ne!(image, adjusted);
    next.eye_pack = Some("unselected".into());
    assert!(preview
        .render(&next, PreviewPose::Center, &pack, Some(&g))
        .is_err());
    assert!(preview.temporary.is_none());

    // With desktop rendering unavailable, a locally accepted shader uses one
    // reusable temporary hardware renderer, released once the page is hidden.
    let source=b"float4 VSMain(uint id:SV_VertexID):SV_Position {float2 p=float2((id<<1)&2,id&2);return float4(p*float2(2,-2)+float2(-1,1),0,1);} float4 PSMain():SV_Target {return float4(0,0,1,1);}";
    let custom = ActivePack {
        id: Some("local".into()),
        source: Some(source.to_vec()),
        material_abi: 1,
    };
    next.eye_pack = custom.id.clone();
    let pixels = preview
        .render(&next, PreviewPose::Center, &custom, None)
        .unwrap();
    let i = ((PREVIEW_SIZE.1 / 2 * PREVIEW_SIZE.0 + PREVIEW_SIZE.0 / 2) * 4) as usize;
    assert_eq!(&pixels[i..i + 4], &[0, 0, 255, 255]);
    let cached = preview.temporary.as_ref().unwrap() as *const Gpu;
    let _ = preview
        .render(&next, PreviewPose::Center, &custom, None)
        .unwrap();
    assert_eq!(cached, preview.temporary.as_ref().unwrap() as *const Gpu);
    preview.clear();
    assert!(preview.temporary.is_none() && !preview.temporary_attempted);
}
#[test]
fn millisecond_wait_ceil() {
    let n = Instant::now();
    assert_eq!(ms_until(n + Duration::from_micros(1100), n), 2);
    assert_eq!(ms_until(n, n), 0);
}

#[test]
fn desktop_edit_requires_real_present() {
    use super::surfaces::present_completed;
    use windows::Win32::{
        Foundation::DXGI_STATUS_OCCLUDED, Graphics::Dxgi::DXGI_ERROR_WAS_STILL_DRAWING,
    };
    assert!(present_completed(windows::core::HRESULT(0)));
    assert!(!present_completed(DXGI_STATUS_OCCLUDED));
    assert!(!present_completed(DXGI_ERROR_WAS_STILL_DRAWING));
}
