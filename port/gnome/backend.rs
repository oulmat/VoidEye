//! Linux-only GNOME Wayland wallpaper endpoint. The shell asks for each frame,
//! so there is no off-screen rendering loop when hidden, idle or disconnected.
#[path = "desktop.rs"]
mod desktop;
#[path = "frame.rs"]
mod frame;
#[path = "socket_state.rs"]
mod socket_state;
#[path = "wire.rs"]
mod wire;

use std::{
    fs,
    io::{self, Read, Write},
    net::Shutdown,
    os::unix::{
        ffi::OsStrExt,
        fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
        net::UnixStream,
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant, SystemTime},
};
use voideye_core::config::Store;

pub fn is_gnome_wayland() -> bool {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|s| !s.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"));
    wayland
        && std::env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .split(':')
            .any(|s| s.eq_ignore_ascii_case("GNOME"))
}
// Inspect only; do not connect or disturb an existing renderer/extension client.
pub(crate) fn bridge_available() -> Result<bool, String> {
    let runtime =
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("Missing XDG_RUNTIME_DIR")?);
    let meta = fs::symlink_metadata(&runtime).map_err(|e| e.to_string())?;
    let uid = fs::metadata("/proc/self").map_err(|e| e.to_string())?.uid();
    if !runtime.is_absolute() || !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err("Unsafe XDG_RUNTIME_DIR; GNOME wallpaper not started.".into());
    }
    let path = runtime.join("voideye-gnome-v4.sock");
    match fs::symlink_metadata(&path) {
        Ok(m) if m.file_type().is_socket() && m.uid() == uid => {
            // A stale filesystem socket is not a running bridge. Inspect the
            // kernel's Unix socket table without connecting or unlinking.
            let table = fs::read("/proc/net/unix").map_err(|e| e.to_string())?;
            Ok(socket_state::listed(&table, path.as_os_str().as_bytes()))
        }
        Ok(_) => Err("Desktop bridge path is not a user-owned socket".into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}
fn connect(plasma: bool) -> Result<UnixStream, String> {
    let runtime =
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("Missing XDG_RUNTIME_DIR")?);
    let meta = fs::symlink_metadata(&runtime).map_err(|e| e.to_string())?;
    let uid = fs::metadata("/proc/self").map_err(|e| e.to_string())?.uid();
    if !runtime.is_absolute() || !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err("Unsafe XDG_RUNTIME_DIR; GNOME wallpaper not started.".into());
    }
    let path = runtime.join(if plasma {
        "voideye-plasma-v1.sock"
    } else {
        "voideye-gnome-v4.sock"
    });
    let help = if plasma {
        "Select the VoidEye desktop wallpaper plugin in Plasma before starting the renderer."
    } else {
        "Enable the bundled VoidEye Desktop Bridge extension in a compatible GNOME Wayland session, then press Start Wallpaper again. Preview requires no extension."
    };
    let meta = fs::symlink_metadata(&path).map_err(|e| format!("{help} ({e})"))?;
    if !meta.file_type().is_socket() || meta.uid() != uid {
        return Err("Desktop bridge path is not a user-owned socket".into());
    }
    let s = UnixStream::connect(&path).map_err(|e| format!("{help} ({e})"))?;
    s.set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|e| e.to_string())?;
    s.set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    Ok(s)
}
fn modified(dir: &Path) -> Option<(SystemTime, u64)> {
    let m = fs::symlink_metadata(dir.join("VoidEye.json")).ok()?;
    Some((m.modified().ok()?, m.len()))
}
pub fn run(dir: PathBuf, duration: Option<Duration>) -> Result<(), String> {
    run_bridge(dir, duration, false)
}
pub(crate) fn run_plasma(dir: PathBuf, duration: Option<Duration>) -> Result<(), String> {
    run_bridge(dir, duration, true)
}
// A fresh sparse tmpfs file for this connection only. Never truncate a
// published mapping. Drop the directory entry once Shell acknowledges mapping.
struct Shared {
    file: fs::File,
    path: Option<PathBuf>,
}
impl Shared {
    fn open(socket: &mut UnixStream) -> io::Result<Self> {
        let mut token = [0; 16];
        fs::File::open("/dev/urandom")?.read_exact(&mut token)?;
        let name = format!("voideye-{:032x}.frames", u128::from_be_bytes(token));
        let path = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap()).join(name);
        let file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)?;
        let shared = Self {
            file,
            path: Some(path),
        };
        shared.file.set_len(desktop::CAPACITY as u64)?;
        socket.write_all(b"VEM3")?;
        socket.write_all(&token)?;
        Ok(shared)
    }
    fn unlink(&mut self) {
        if let Some(path) = self.path.take() {
            if let (Ok(a), Ok(b)) = (fs::symlink_metadata(&path), self.file.metadata()) {
                if a.dev() == b.dev() && a.ino() == b.ino() {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }
}
impl Drop for Shared {
    fn drop(&mut self) {
        self.unlink();
    }
}
fn run_bridge(dir: PathBuf, duration: Option<Duration>, plasma: bool) -> Result<(), String> {
    let mut socket = connect(plasma)?;
    let stop = Arc::new(AtomicBool::new(false));
    if std::env::var("VOIDEYE_CONTROL_PIPE").as_deref() == Ok("1") {
        let flag = stop.clone();
        let peer = socket.try_clone().map_err(|e| e.to_string())?;
        std::thread::Builder::new()
            .name("GNOME wallpaper lease".into())
            .spawn(move || {
                let mut input = io::stdin().lock();
                let mut b = [0u8; 32];
                loop {
                    match input.read(&mut b) {
                        Ok(0) => break,
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                        _ => {}
                    }
                }
                flag.store(true, Ordering::Release);
                let _ = peer.shutdown(Shutdown::Both);
                // Normal exit is immediate. If the controller *crashed* while
                // the dedicated child was stuck inside driver code, nobody is
                // left to perform Settings' usual kill-and-wait fallback.
                // The socket is already closed and the desktop is restored.
                std::thread::sleep(Duration::from_millis(600));
                std::process::exit(0);
            })
            .map_err(|e| e.to_string())?;
    }
    let deadline = duration.map(|d| Instant::now() + d);
    let mut cfg = Store::open(dir.clone()).config();
    let mut stamp = modified(&dir);
    let mut next_refresh = Instant::now();
    let mut renderer: Option<frame::Renderer> = None;
    let mut frames = 0u64;
    let mut shared = if plasma {
        None
    } else {
        Some(Shared::open(&mut socket).map_err(|e| e.to_string())?)
    };
    let mut buffer = [0; desktop::REQUEST];
    let b = &mut buffer[..if plasma { 16 } else { desktop::REQUEST }];
    let mut pixels = Vec::new();
    let mut used = 0;
    let mut last_piece = Instant::now();
    let mut next_frame = Instant::now();
    let power = crate::platform::linux_power::SessionPower::new();
    loop {
        if stop.load(Ordering::Acquire) {
            break;
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            if frames == 0 {
                return Err("Desktop bridge timed run ended before any eye frame was sent".into());
            }
            break;
        }
        match socket.read(&mut b[used..]) {
            Ok(0) if stop.load(Ordering::Acquire) => break,
            Ok(0) => {
                return Err("Desktop bridge disconnected; native background host detached.".into())
            }
            Ok(n) => {
                used += n;
                last_piece = Instant::now();
                if used != b.len() {
                    continue;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::WouldBlock
                        | io::ErrorKind::Interrupted
                ) =>
            {
                if used > 0 && last_piece.elapsed() > Duration::from_secs(3) {
                    return Err("Incomplete GNOME request".into());
                }
                continue;
            }
            Err(_) if stop.load(Ordering::Acquire) => break,
            Err(e) => return Err(e.to_string()),
        }
        used = 0;

        let now = Instant::now();
        if now >= next_refresh {
            let s = modified(&dir);
            if s != stamp {
                let store = Store::open(dir.clone());
                if store.warning.is_none() {
                    let next = store.config();
                    let checked = if let Some(id) = next
                        .eye_pack
                        .as_deref()
                        .filter(|id| crate::shader::linux_packs::is_local(id))
                    {
                        crate::shader::linux_packs::checked(id, |candidate| {
                            if let Some(r) = renderer.as_mut() {
                                r.check_shader(candidate)
                            } else {
                                Ok(())
                            }
                        })
                        .map(|_| ())
                    } else {
                        Ok(())
                    };
                    match checked {
                        Ok(()) => cfg = next,
                        Err(e) => eprintln!("Desktop bridge retained previous eye: {e}"),
                    }
                    // Retry upon a new explicit Apply, not on every frame.
                    stamp = s;
                }
            }
            next_refresh = now + Duration::from_millis(500);
        }
        let snap = power.snapshot();
        if let Some(shared) = shared.as_mut() {
            let batch = desktop::Batch::parse((&*b).try_into().unwrap())?;
            shared.unlink();
            let reply = render_batch(
                &batch,
                &shared.file,
                &mut renderer,
                &cfg,
                snap,
                &mut next_frame,
                &mut frames,
                &stop,
            )?;
            if stop.load(Ordering::Acquire) {
                break;
            }
            socket.write_all(&reply).map_err(|e| e.to_string())?;
            continue;
        }
        let req = wire::Request::parse((&*b).try_into().unwrap())?;
        if snap.paused(cfg.gaming_mode, req.fullscreen) {
            if let Some(renderer) = renderer.as_mut() {
                renderer.reset(0, now);
            }
            socket
                .write_all(&wire::reply(None, 500))
                .map_err(|e| e.to_string())?;
            continue;
        }
        // Independently bound CPU/GPU usage even if a buggy client ignores the requested delay.
        if now < next_frame {
            std::thread::sleep(next_frame - now);
        }
        if stop.load(Ordering::Acquire) {
            break;
        }
        if renderer.is_none() {
            renderer = Some(frame::Renderer::new(&cfg)?);
        }
        let r = renderer.as_mut().unwrap();
        let delay = (1000 / r.rate(snap.cap_fps(cfg.fps_limit), 1).min(20)).clamp(50, 1000) as u16;
        let job = r.submit(0, "Plasma", req, &cfg, 1, true)?;
        let size = job.size;
        r.finish(job, frame::Destination::Plasma(&mut pixels))?;
        let result = socket
            .write_all(&wire::reply(Some(size), delay))
            .and_then(|_| socket.write_all(&pixels));
        if stop.load(Ordering::Acquire) {
            break;
        }
        result.map_err(|e| e.to_string())?;
        next_frame = Instant::now() + Duration::from_millis(u64::from(delay));
        if frames == 0 {
            eprintln!(
                "Desktop bridge: first authored frame {}x{} sent",
                size[0], size[1]
            );
        }
        frames += 1;
    }
    eprintln!("VoidEye desktop bridge: {frames} frames sent; detached.");
    Ok(())
}

fn render_batch(
    batch: &desktop::Batch,
    file: &fs::File,
    renderer: &mut Option<frame::Renderer>,
    cfg: &voideye_core::contracts::Config,
    snap: crate::platform::linux_power::Snapshot,
    next_frame: &mut Instant,
    frames: &mut u64,
    stop: &AtomicBool,
) -> Result<[u8; desktop::RESPONSE], String> {
    let selected = |o: &desktop::Output| o.selected(&cfg.monitors);
    let active = |o: &desktop::Output| {
        selected(o) && !batch.locked && !snap.paused(cfg.gaming_mode, o.sample.fullscreen)
    };
    let count = batch.outputs.iter().filter(|o| active(o)).count();
    if count != 0 && renderer.is_none() {
        *renderer = Some(frame::Renderer::new(cfg)?);
    }
    let period = if count == 0 {
        500_000
    } else {
        1_000_000
            / renderer
                .as_ref()
                .unwrap()
                .rate(snap.cap_fps(cfg.fps_limit), count)
    };
    let mut reply = batch.header(period);
    let interval = Duration::from_micros(period.into());
    if count != 0 && Instant::now() < *next_frame {
        std::thread::sleep(next_frame.saturating_duration_since(Instant::now()));
    }
    if stop.load(Ordering::Acquire) {
        return Ok(reply);
    }
    let start = Instant::now();
    let mut jobs = Vec::with_capacity(count);
    let mut offset = 0;
    if let Some(r) = renderer.as_mut() {
        r.retain(batch.outputs.len());
    }
    for (i, o) in batch.outputs.iter().enumerate() {
        let row = &mut reply[12 + 8 * i..20 + 8 * i];
        if let Some(r) = renderer.as_mut() {
            r.screen(i, &o.id, cfg);
        }
        if !active(o) {
            if let Some(r) = renderer.as_mut() {
                r.reset(i, start);
            }
            row[4] = if selected(o) {
                desktop::PAUSE
            } else {
                desktop::REMOVE
            };
            continue;
        }
        let job = renderer
            .as_mut()
            .unwrap()
            .submit(i, &o.id, o.sample, cfg, count, false)?;
        let [w, h] = job.size;
        row[..2].copy_from_slice(&(w as u16).to_le_bytes());
        row[2..4].copy_from_slice(&(h as u16).to_le_bytes());
        let length = u64::from(job.pitch) * u64::from(h);
        jobs.push((offset, job));
        offset += length;
        if offset > desktop::CAPACITY as u64 {
            return Err("GNOME frame budget exceeded".into());
        }
    }
    // Submit all outputs before polling any mapping. The next request
    // releases this entire batch, never overwrite a slot during upload.
    if count != 0 {
        let r = renderer.as_mut().unwrap();
        for (offset, job) in jobs {
            r.finish(job, frame::Destination::Shared(file, offset))?;
        }
        r.adapt(start.elapsed(), interval);
        *next_frame = start + interval;
        if *frames == 0 {
            eprintln!("GNOME: {count} active outputs, {offset} bytes, target period {period} us");
        }
        *frames += count as u64;
    }

    Ok(reply)
}
