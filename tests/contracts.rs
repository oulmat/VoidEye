//! Structural invariants validated independently of renderer / Win32 setup.
#[path = "../src/contracts.rs"]
#[allow(dead_code)]
mod contracts;

use contracts::{Config, FrameUniforms, Language, Preset};
use std::mem::{align_of, offset_of, size_of};

#[test]
fn hlsl_constant_buffer_matches_seven_float4_registers() {
    assert_eq!(size_of::<FrameUniforms>(), 112);
    assert_eq!(align_of::<FrameUniforms>(), 16);
    assert_eq!(
        [offset_of!(FrameUniforms,screen), offset_of!(FrameUniforms,eye),
         offset_of!(FrameUniforms,motion), offset_of!(FrameUniforms,clock),
         offset_of!(FrameUniforms,color), offset_of!(FrameUniforms,effects),
         offset_of!(FrameUniforms,shape)], [0,16,32,48,64,80,96]);
}

#[test]
fn preset_names_and_gpu_abi_are_stable() {
    let names = ["Original","Crimson","Terminal","Void","Corrupted","Abyss"];
    for (i, p) in Preset::ALL.iter().enumerate() {
        assert_eq!(*p as usize, i);
        assert_eq!(p.name(), names[i]);
        let encoded=serde_json::to_string(p).unwrap();
        assert_eq!(serde_json::from_str::<Preset>(&encoded).unwrap(), *p);
    }
}

#[test]
fn older_partial_portable_configs_receive_safe_defaults() {
    let c:Config = serde_json::from_str(r#"{"preset":"Terminal","fps_limit":30}"#).unwrap();
    assert_eq!(c.fps_limit,30);
    assert_eq!(c.language, Language::English);
    assert_eq!(c.preset, Preset::Terminal);
    assert!(!c.autostart, "no implicit user Run key permission");
    assert_eq!(c.position,Config::default().position);
    assert_eq!(serde_json::from_slice::<Config>(&serde_json::to_vec(&c).unwrap()).unwrap(), c);
}

#[test]
fn language_codes_and_unknown_locale_fallback() {
    for (code, language) in [("en", Language::English), ("ru", Language::Russian), ("xx", Language::English)] {
        let c: Config = serde_json::from_value(serde_json::json!({"language": code})).unwrap();
        assert_eq!(c.language, language);
    }
    assert_eq!(serde_json::to_string(&Language::English).unwrap(), "\"en\"");
    assert_eq!(serde_json::to_string(&Language::Russian).unwrap(), "\"ru\"");
}
