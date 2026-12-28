fn main() {
    println!("cargo:rerun-if-changed=src/platform/macos_native.m");
    println!("cargo:rerun-if-changed=src/platform/macos_session.m");
    println!("cargo:rerun-if-changed=src/platform/macos_gpu_native.m");
    println!("cargo:rerun-if-changed=src/platform/macos_power.m");
    println!("cargo:rerun-if-changed=src/platform/macos_power.h");
    println!("cargo:rerun-if-changed=src/platform/macos_reveal_gate.h");
    println!("cargo:rerun-if-changed=src/platform/macos_server_evidence.h");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    // clang uses the SDK selected by xcrun/Xcode. No private APIs or runtime tools.
    cc::Build::new()
        .file("src/platform/macos_native.m")
        .file("src/platform/macos_session.m")
        .file("src/platform/macos_gpu_native.m")
        .file("src/platform/macos_power.m")
        .flag("-fobjc-arc")
        .flag("-fobjc-exceptions")
        .compile("voideye_macos_desktop");
    println!("cargo:rustc-link-lib=framework=AppKit");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=framework=CoreGraphics");
    println!("cargo:rustc-link-lib=framework=CoreFoundation");
    println!("cargo:rustc-link-lib=framework=ServiceManagement");
    println!("cargo:rustc-link-lib=framework=QuartzCore");
    println!("cargo:rustc-link-lib=framework=IOKit");
    println!("cargo:rustc-link-lib=objc");
}
