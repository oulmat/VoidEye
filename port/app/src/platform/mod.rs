use winit::{window::{Window, WindowAttributes}};
use voideye_core::contracts::MonitorInfo;

#[derive(Clone, Copy, Debug, Default)]
pub struct DesktopInput {
    pub pointer: Option<[i32; 2]>,
    pub left_down: bool,
    pub suppress_click: bool,
}
#[cfg(target_os = "linux")]
pub(crate) mod linux_power;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(any(test, target_os = "macos"))]
pub(crate) mod macos_power;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn validate_session() -> Result<(), String> {
    Err("Wallpaper attachment is experimental only on Linux and macOS; use the existing Windows release.".into())
}
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn attributes(attrs: WindowAttributes) -> WindowAttributes { attrs }
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn attach(_: &Window) -> Result<(), String> { validate_session() }
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn poll(_: &Window, _: &MonitorInfo) -> DesktopInput { DesktopInput::default() }
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn healthy(_: &Window) -> bool { false }
