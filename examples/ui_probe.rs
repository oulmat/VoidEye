//! Native UI integration check: no tray or user-visible window. Optional captures use a
//! temporary desktop that this process never switches onto the user's monitor.
#![allow(dead_code)]
#[path = "../src/animation.rs"]
mod animation;
#[path = "../src/config.rs"]
mod config;
#[path = "../src/contracts.rs"]
mod contracts;
#[path = "../src/input.rs"]
mod input;
#[path = "../src/renderer.rs"]
mod renderer;
#[path = "../src/ui.rs"]
mod ui;
fn main() {
    let mut args = std::env::args_os().skip(1).map(std::path::PathBuf::from);
    if let Err(e) = ui::hidden_probe(args.next(), args.next()) {
        eprintln!("UI probe failed: {e}");
        std::process::exit(1);
    }
    println!("UI probe: 5 console modules, sticky editor preview, collapsibles, per-eye materials/poses, local ABI gates, controls, packs, GPU pixel buffer, tray callback, small-window scroll and close-to-hide; no user-visible window, wallpaper or registry change.");
}
