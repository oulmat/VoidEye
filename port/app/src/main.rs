#[cfg(target_os = "linux")]
#[path = "../../gnome/backend.rs"]
mod gnome;
mod gpu;
#[cfg(any(target_os = "macos", test))]
mod macos_helper;
mod platform;
mod settings;
mod shader;
mod wallpaper;

use std::{path::PathBuf, time::Duration};

struct Options {
    mode: Mode,
    dir: PathBuf,
    duration: Option<Duration>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode { #[cfg(any(target_os = "linux", target_os = "macos"))] SessionStart, Settings, Preview, Wallpaper, SelfTest, ListMonitors }

fn parse() -> Result<Option<Options>, String> {
    let mut args = std::env::args_os().skip(1);
    let mut mode = None;
    let mut dir = None;
    let mut duration = None;
    while let Some(arg) = args.next() {
        let a = arg.to_str().ok_or("Invalid argument encoding")?;
        match a {
            "--help" | "-h" => {
                println!("VoidEye portable prototype\n--settings | --preview | --wallpaper | --self-test | --list-monitors\n--config-dir DIRECTORY  --duration-ms N (preview/wallpaper smoke tests)");
                return Ok(None);
            }
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            "--session-start" => {
                if mode.replace(Mode::SessionStart).is_some() {return Err("Choose only one mode".into());}
            }
            "--config-dir" => {
                dir = Some(PathBuf::from(args.next().ok_or("--config-dir requires a directory")?));
            }
            "--duration-ms" => {
                let ms = args.next().ok_or("--duration-ms requires a value")?;
                let n: u64 = ms.to_str().ok_or("Invalid duration")?.parse().map_err(|_| "Invalid duration")?;
                if !(100..=3_600_000).contains(&n) { return Err("Duration must be between 100 and 3600000 ms".into()); }
                duration = Some(Duration::from_millis(n));
            }
            "--settings" | "--preview" | "--wallpaper" | "--self-test" | "--list-monitors" => {
                if mode.is_some() { return Err("Choose only one mode".into()); }
                mode = Some(match a { "--settings" => Mode::Settings, "--preview" => Mode::Preview, "--wallpaper" => Mode::Wallpaper, "--list-monitors" => Mode::ListMonitors, _ => Mode::SelfTest });
            }
            _ => return Err(format!("Unknown argument: {a}")),
        }
    }
    let mode = mode.unwrap_or(Mode::Settings);
    if duration.is_some() && !matches!(mode, Mode::Preview | Mode::Wallpaper) { return Err("--duration-ms is only for preview/wallpaper".into()); }
    let dir = match dir { Some(d) => d, None => voideye_core::config::try_default_config_dir()? };
    if dir.as_os_str().is_empty() { return Err("No configuration directory; supply --config-dir".into()); }
    Ok(Some(Options { mode, dir, duration }))
}
fn run() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let current = std::env::current_exe().map_err(|e| e.to_string())?;
        if macos_helper::is_login_helper(&current) {
            extern "C" { fn ve_mac_session_launch_controller() -> std::ffi::c_int; }
            let _ = unsafe { ve_mac_session_launch_controller() };
            // A Login Item must not relaunch-loop after a failed open.
            return Ok(());
        }
    }
    let Some(o) = parse()? else { return Ok(()); };
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    shader::linux_packs::init(o.dir.clone())?;
    #[cfg(target_os = "macos")]
    {
        let current=std::env::current_exe().map_err(|e| e.to_string())?;
        if macos_helper::is_wallpaper_helper(&current) && o.mode!=Mode::Wallpaper {
            return Err("The wallpaper agent supports --wallpaper only; open VoidEye.app for settings.".into());
        }
        if o.mode==Mode::Wallpaper {
            let program=macos_helper::wallpaper_program(&current)?;
            if program!=current {
                // Keep the command-line contract, but launch a separate LS
                // identity without creating AppKit/foreground settings here.
                let mut cmd=std::process::Command::new(program);
                cmd.arg("--wallpaper").arg("--config-dir").arg(&o.dir);
                if let Some(duration)=o.duration {
                    cmd.arg("--duration-ms").arg(duration.as_millis().to_string());
                }
                let status=cmd.status().map_err(|e| e.to_string())?;
                return if status.success() {Ok(())} else {Err(format!("wallpaper agent exited ({status})"))};
            }
        }
    }
    #[cfg(target_os = "linux")]
    if o.mode == Mode::Wallpaper && gnome::is_gnome_wayland() {
        return gnome::run(o.dir, o.duration);
    }
    match o.mode {
        Mode::SelfTest => {
            println!("{}", gpu::self_test()?);
            Ok(())
        }
        Mode::ListMonitors => wallpaper::list_monitors(),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Mode::SessionStart => settings::run_at_login(o.dir),
        Mode::Settings => settings::run(o.dir),
        Mode::Preview => wallpaper::run(o.dir, false, o.duration),
        Mode::Wallpaper => wallpaper::run(o.dir, true, o.duration),
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("VoidEye: {e}");
        std::process::exit(1);
    }
}
