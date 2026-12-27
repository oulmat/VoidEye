#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod animation;
mod app;
mod config;
mod contracts;
mod desktop;
mod diagnostics;
mod eye_packs;
mod input;
mod performance;
mod renderer;
mod ui;

use crate::contracts::i18n::{lfmt, tr};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Desktop,
    Preview,
    SelfTest,
    Benchmark,
    Help,
}
pub struct Options {
    pub mode: Mode,
    pub duration: Option<Duration>,
    pub config_dir: Option<PathBuf>,
    pub report: Option<PathBuf>,
    pub eye_pack: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub paused: bool,
    pub silent: bool,
}
impl Options {
    fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, String> {
        let mut o = Self {
            mode: Mode::Desktop,
            duration: None,
            config_dir: None,
            report: None,
            eye_pack: None,
            width: 1920,
            height: 1080,
            fps: 60,
            paused: false,
            silent: false,
        };
        let mut args = args.into_iter();
        while let Some(a) = args.next() {
            let arg = a.to_str().ok_or(tr("Недопустимый аргумент"))?;
            let mut next = || {
                args.next()
                    .ok_or_else(|| lfmt!("{arg} requires a value", "После {arg} нужно значение"))
            };
            let mode = match arg {
                "--help" | "-h" => Some(Mode::Help),
                "--preview" => Some(Mode::Preview),
                "--self-test" => Some(Mode::SelfTest),
                "--benchmark" => Some(Mode::Benchmark),
                "--duration-ms" => {
                    o.duration =
                        Some(Duration::from_millis(number(next()?, 1, 86_400_000)? as u64));
                    None
                }
                "--config-dir" => {
                    o.config_dir = Some(next()?.into());
                    None
                }
                "--eye-pack" => {
                    let id = next()?.into_string().map_err(|_| "Invalid eye pack ID")?;
                    if !eye_packs::valid_id(&id) {
                        return Err("Invalid eye pack ID".into());
                    }
                    o.eye_pack = Some(id);
                    None
                }
                "--report" => {
                    o.report = Some(next()?.into());
                    None
                }
                "--width" => {
                    o.width = number(next()?, 64, 7680)?;
                    None
                }
                "--height" => {
                    o.height = number(next()?, 64, 4320)?;
                    None
                }
                "--fps" => {
                    o.fps = number(next()?, 1, 240)?;
                    None
                }
                "--paused" => {
                    o.paused = true;
                    None
                }
                "--autostart" => {
                    o.silent = true;
                    None
                }
                _ => return Err(lfmt!("Unknown option: {arg}", "Неизвестный параметр: {arg}")),
            };
            if let Some(m) = mode {
                if o.mode != Mode::Desktop {
                    return Err(tr("Выберите только один режим запуска").into());
                }
                o.mode = m;
            }
        }
        if o.eye_pack.is_some() && o.mode != Mode::SelfTest {
            return Err(
                "--eye-pack is only used with --self-test. Select a desktop eye in Settings."
                    .into(),
            );
        }
        Ok(o)
    }
}
fn number(s: OsString, min: u32, max: u32) -> Result<u32, String> {
    let v = s
        .to_str()
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|v| (*v >= min) && (*v <= max));
    v.ok_or_else(|| lfmt!("Expected a number from {min} to {max}", "Требуется число от {min} до {max}"))
}
const HELP:&str="VoidEye: launch without arguments to start the wallpaper.\n--duration-ms N --report FILE  (Present report when switching looks)\n--preview [--duration-ms N] [--config-dir DIR]\n--self-test [--eye-pack ID --config-dir DIR] [--report FILE]\n--benchmark [--width 1920 --height 1080 --fps 60 --duration-ms 12000] [--paused] [--report FILE]";
fn main() {
    let o = match Options::parse(std::env::args_os().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n{HELP}");
            std::process::exit(2)
        }
    };
    if o.mode == Mode::Help {
        println!("{HELP}");
        return;
    }
    let diagnostic = matches!(o.mode, Mode::SelfTest | Mode::Benchmark);
    let result = if diagnostic {
        diagnostics::run(&o)
    } else {
        app::run(&o)
    };
    if let Err(e) = result {
        eprintln!("VoidEye: {e}");
        if diagnostic {
            if let Some(path) = o.report.as_deref() {
                let _ = config::atomic_write(
                    path,
                    serde_json::json!({"success":false,"error":e})
                        .to_string()
                        .as_bytes(),
                );
            }
        } else if o.duration.is_none() {
            use windows::core::{w, HSTRING};
            use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
            unsafe {
                MessageBoxW(None, &HSTRING::from(e), w!("VoidEye"), MB_OK | MB_ICONERROR);
            }
        }
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_mixed_modes() {
        assert!(Options::parse(["--self-test", "--preview"].map(OsString::from)).is_err())
    }
    #[test]
    fn rejects_screen_bomb() {
        assert!(Options::parse(["--benchmark", "--width", "199999"].map(OsString::from)).is_err())
    }
}
