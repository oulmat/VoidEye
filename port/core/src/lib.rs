//! Portable companion to the native v0.1.1 release. No windowing or graphics API
//! is used here. Compile from the repository, not a standalone copy of this crate.
#[path = "../../../src/contracts.rs"]
pub mod contracts;
pub use contracts::i18n;
#[path = "../../../src/animation.rs"]
pub mod animation;
pub mod config;
pub mod eye_packs;
pub mod input;
mod local_fs;
pub mod renderer;
pub use config::default_config_dir;
