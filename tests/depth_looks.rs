//! Independent per-design settings regression. Does not read the user's real profile.
#![cfg(windows)]
#[path = "../src/contracts.rs"]
#[allow(dead_code)]
mod contracts;
#[path = "../src/config.rs"]
#[allow(dead_code)]
mod config;
use contracts::{Config, Design, LookUniforms, MaterialMode, Preset};
use config::Store;
use std::mem::{align_of, offset_of, size_of};
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn second_buffer_matches_hlsl_exactly() {
    assert_eq!(size_of::<LookUniforms>(),80);
    assert_eq!(align_of::<LookUniforms>(),16);
    assert_eq!([offset_of!(LookUniforms,material0),offset_of!(LookUniforms,material1),
        offset_of!(LookUniforms,material2),offset_of!(LookUniforms,material3),
        offset_of!(LookUniforms,geometry)],[0,16,32,48,64]);
    for (i,mode) in MaterialMode::ALL.into_iter().enumerate() {
        let mut c=Config::default();
        c.material.mode=mode;
        c.material.regions=31;
        let l=LookUniforms::from_config(&c);
        assert_eq!(l.material0[0],i as f32);
        assert_eq!(l.material3[2],31.);
    }
}
#[test]
fn catalog_and_local_identity_keys_do_not_collide() {
    use std::collections::BTreeSet;
    let mut keys=BTreeSet::new();
    for d in Design::ALL {
        let mut c=Config::default();
        c.preset=d.preset;
        c.eye_pack=d.id.map(str::to_owned);
        assert!(keys.insert(c.design_key()));
    }
    let mut c=Config::default();
    c.eye_pack=Some("vesper".into());
    assert!(keys.insert(c.design_key()));
    assert_eq!(keys.len(),10);
    c.eye_pack=Some("LACUNA".into());
    assert_eq!(c.design_key(),"builtin:lacuna");
}
#[test]
fn factory_reset_preserves_every_global_and_current_design_identity() {
    // All factory presets plus a case-sensitive local ID. All non-default
    // global fields are tested against the result from a fresh factory recipe.
    for d in Design::ALL.into_iter().map(Some).chain([None]) {
        let mut current=Config::default();
        if let Some(d)=d {config::design(&mut current,d)} else {current.eye_pack=Some("MY-local".into());current.preset=Preset::Abyss;}
        current.size=1.54;current.position=[0.31,0.69];
        current.monitors=vec!["monitor-1".into()];current.fps_limit=43;current.quality=0.7;
        current.autostart=true;current.gaming_mode=false;
        current.performance_mode=contracts::PerformanceMode::Eco;
        current.react_clicks=false;current.click_sensitivity=1.8;current.click_contraction=0.2;
        current.click_shake=0.1;current.click_glitch=0.4;current.click_recovery=2.3;
        let mut expect=current.clone();
        let actual_pack=current.eye_pack.clone();
        config::design(&mut expect,d.unwrap_or(Design::ALL[0]));
        expect.eye_pack=actual_pack;
        current.material.mode=MaterialMode::Braille;current.color=[0.1,0.3,0.2];
        current.depth_strength=0.4;current.idle_rate=2.1;current.sleep_delay_s=20.;
        current.tracking_speed=2.8;current.glow=0.;current.enable_blink=false;
        let key=current.design_key();
        config::reset_look(&mut current);
        assert_eq!(current.design_key(),key);
        assert_eq!(current,expect);
    }
}
#[test]
fn independent_materials_survive_switch_copy_reset_and_restart() {
    let dir=std::env::current_dir().unwrap().join("qa-artifacts").join(format!(
        "look-store-{}-{}",std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    let mut s=Store::open(dir.clone());
    let mut a=Config::default();
    a.material.mode=MaterialMode::Braille;a.material.scale=11.;
    a.material.tint=[0.12,0.6,0.8];a.material.regions=3;
    a.color=[0.7,0.3,0.2];
    a.depth_yaw=41.;
    a.fps_limit=37;a.position=[0.2,0.7];a.monitors=vec!["test-monitor".into()];
    s.remember(&a);
    let mut b=s.switch(&a,Preset::Abyss,None);
    assert_eq!(b.fps_limit,a.fps_limit);
    assert_eq!(b.position,a.position);
    assert_eq!(b.monitors,a.monitors);
    assert_ne!(b.material,a.material);
    b.material.mode=MaterialMode::Hatch;b.material.scale=19.;
    b.color=[0.2,0.4,0.7];
    s.save_preset("before-reset",&b).unwrap();
    s.remember(&b);
    let a2=s.switch(&b,Preset::Original,None);
    assert_eq!(a.material,a2.material);
    assert_eq!(a.color,a2.color);
    assert_eq!(a.depth_yaw,a2.depth_yaw);
    s.save(&a2).unwrap();
    let mut s=Store::open(dir.clone());
    let a3=s.config();
    assert_eq!(a3.material,a.material);
    let b2=s.switch(&a3,Preset::Abyss,None);
    assert_eq!(b2.material,b.material);
    assert_eq!(b2.color,b.color);
    let key=b2.design_key();
    s.copy_material_to(&key,&a3).unwrap();
    let mut b3=s.switch(&a3,Preset::Abyss,None);
    assert_eq!(b3.material,a3.material);
    assert_eq!(b3.color,b2.color,"copy only material, do not overwrite recipient look");
    config::reset_look(&mut b3);
    assert_ne!(b3.material,a3.material);
    assert_eq!(b3.fps_limit,a3.fps_limit);
    assert_eq!(b3.design_key(),key);
    s.save(&b3).unwrap();
    let s=Store::open(dir.clone());
    assert_eq!(s.config().material,b3.material);
    assert_eq!(s.switch(&s.config(),Preset::Original,None).material,a3.material,
        "reset of B must not alter A");
    assert_eq!(s.load_preset("before-reset",&s.config()).unwrap().material,b.material,
        "reset must not delete or overwrite a separately saved profile");
    // Unique fixtures under project-local qa-artifacts. No recursive deletion.
    std::fs::remove_file(dir.join("VoidEye.json")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn redesigned_shaders_satisfy_size_abi_and_no_include_contract() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let classic = std::fs::read_to_string(root.join("shaders/eye.hlsl")).unwrap();
    assert!(!classic.contains("#include"), "classic shader must be self-contained");
    assert!(classic.contains("register(b0)") && classic.contains("register(b1)"));
    assert!(classic.contains("VSMain") && classic.contains("PSMain"));
    for pack in ["lacuna", "noctiluca", "rubric", "vesper"] {
        let dir = root.join("eye-pack-examples").join(pack);
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["version"], 1, "{pack} manifest version");
        assert_eq!(manifest["material_abi"], 2, "{pack} manifest material_abi");
        let shader_file = manifest["shader"].as_str().unwrap();
        let raw = std::fs::read(dir.join(shader_file)).unwrap();
        assert!(raw.len() <= 256 * 1024, "{pack} exceeds 256 KiB pack limit");
        let text = std::str::from_utf8(&raw).unwrap();
        assert!(!text.contains("#include"), "{pack} must not use #include");
        assert!(
            text.contains("register(b0)") && text.contains("register(b1)"),
            "{pack} missing b0/b1 registers"
        );
        assert!(
            text.contains("VSMain") && text.contains("PSMain"),
            "{pack} missing entry points"
        );
    }
}


