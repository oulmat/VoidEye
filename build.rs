use std::{env, path::PathBuf, process::Command};
#[path = "src/compiler.rs"]
mod compiler;
fn main() {
    println!("cargo:rerun-if-changed=assets/voideye.manifest");
    println!("cargo:rerun-if-changed=assets/voideye.rc");
    println!("cargo:rerun-if-changed=assets/voideye.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=src/compiler.rs");
    for id in ["classic", "lacuna", "noctiluca", "rubric"] {
        let path = if id == "classic" {
            "shaders/eye.hlsl".to_string()
        } else {
            format!("eye-pack-examples/{id}/eye.hlsl")
        };
        println!("cargo:rerun-if-changed={path}");
        let src = std::fs::read(&path).unwrap();
        let (vs, ps) = compiler::compile_stages(&src).unwrap_or_else(|e| panic!("{path}: {e}"));
        std::fs::write(dir.join(format!("{id}.vs")), vs).unwrap();
        std::fs::write(dir.join(format!("{id}.ps")), ps).unwrap();
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("voideye-manifest.o");
    let windres =
        env::var_os("VOID_EYE_WINDRES").unwrap_or_else(|| "x86_64-w64-mingw32-windres.exe".into());
    let st = Command::new(windres)
        .args([
            "-I",
            "assets",
            "-i",
            "assets/voideye.rc",
            "-O",
            "coff",
            "-o",
        ])
        .arg(&out)
        .status()
        .expect("Run scripts/env.ps1 before building: windres is required");
    assert!(st.success(), "Executable resources compile failed");
    println!("cargo:rustc-link-arg={}", out.display());
}
