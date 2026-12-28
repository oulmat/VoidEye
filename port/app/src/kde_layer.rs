//! Native background-only Wayland client. This surface never receives seat input.
use super::{shader_key, stamp};
use crate::platform::linux_power::SessionPower;
use std::{
    collections::BTreeMap,
    io,
    os::fd::AsRawFd,
    path::PathBuf,
    time::{Duration, Instant},
};
use voideye_core::{
    config::{self, Store},
    contracts::Config,
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_callback, wl_compositor, wl_output, wl_region, wl_registry, wl_surface},
    Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as shell, zwlr_layer_surface_v1 as layer,
};
#[path = "kde_layer_gpu.rs"]
mod gpu;

fn err(e: impl std::fmt::Display) -> String {
    format!("Wayland background: {e}")
}

pub(super) fn is_session() -> bool {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|s| !s.is_empty())
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"));
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    wayland
        && (desktop.split(':').any(|s| s.eq_ignore_ascii_case("KDE"))
            || std::env::var("VOIDEYE_WLR_BACKGROUND").as_deref() == Ok("1"))
}

struct Surface {
    gpu: Option<gpu::Output>,
    role: layer::ZwlrLayerSurfaceV1,
    wl: wl_surface::WlSurface,
    size: Option<[u32; 2]>,
    frame_ready: bool,
    next: Instant,
}
impl Drop for Surface {
    fn drop(&mut self) {
        // The WGPU swapchain must release its wl_surface before the role owner destroys it.
        drop(self.gpu.take());
        self.role.destroy();
        self.wl.destroy();
    }
}
struct Output {
    proxy: wl_output::WlOutput,
    id: String,
    ready: bool,
    scale: i32,
    mode: [i32; 2],
    rotated: bool,
    slot: Option<Surface>,
}
impl Drop for Output {
    fn drop(&mut self) {
        drop(self.slot.take());
        if self.proxy.version() >= 3 {
            self.proxy.release();
        }
    }
}
#[derive(Default)]
struct State {
    compositor: Option<(u32, wl_compositor::WlCompositor)>,
    shell: Option<(u32, shell::ZwlrLayerShellV1)>,
    outputs: BTreeMap<u32, Output>,
    fault: Option<String>,
}
impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        s: &mut Self,
        reg: &wl_registry::WlRegistry,
        e: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        match e {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_compositor" if s.compositor.is_none() && version >= 3 => {
                    s.compositor = Some((name, reg.bind(name, version.min(4), q, ())))
                }
                "zwlr_layer_shell_v1" if s.shell.is_none() => {
                    s.shell = Some((name, reg.bind(name, version.min(4), q, ())))
                }
                "wl_output" if version >= 2 && s.outputs.len() < 32 => {
                    let proxy = reg.bind(name, version.min(4), q, name);
                    s.outputs.insert(
                        name,
                        Output {
                            proxy,
                            id: format!("Output #{name}"),
                            ready: false,
                            scale: 1,
                            mode: [0, 0],
                            rotated: false,
                            slot: None,
                        },
                    );
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => {
                s.outputs.remove(&name);
                if s.compositor.as_ref().is_some_and(|v| v.0 == name)
                    || s.shell.as_ref().is_some_and(|v| v.0 == name)
                {
                    s.fault=Some("Compositor withdrew background protocol; stopped without creating a fallback window.".into());
                }
            }
            _ => {}
        }
    }
}
delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_region::WlRegion);
delegate_noop!(State: ignore shell::ZwlrLayerShellV1);
delegate_noop!(State: ignore wl_surface::WlSurface);
impl Dispatch<wl_output::WlOutput, u32> for State {
    fn event(
        s: &mut Self,
        _: &wl_output::WlOutput,
        e: wl_output::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(o) = s.outputs.get_mut(id) else {
            return;
        };
        match e {
            wl_output::Event::Done => o.ready = true,
            wl_output::Event::Name { name }
                if !name.is_empty() && name.len() <= 256 && !name.chars().any(char::is_control) =>
            {
                o.id = name
            }
            wl_output::Event::Scale { factor } if (1..=16).contains(&factor) => {
                o.scale = factor;
            }
            wl_output::Event::Geometry {
                transform: wayland_client::WEnum::Value(t),
                ..
            } => {
                o.rotated = matches!(
                    t,
                    wl_output::Transform::_90
                        | wl_output::Transform::_270
                        | wl_output::Transform::Flipped90
                        | wl_output::Transform::Flipped270
                )
            }
            wl_output::Event::Mode {
                flags: wayland_client::WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => o.mode = [width, height],
            _ => {}
        }
    }
}
impl Dispatch<layer::ZwlrLayerSurfaceV1, u32> for State {
    fn event(
        s: &mut Self,
        role: &layer::ZwlrLayerSurfaceV1,
        e: layer::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(o) = s.outputs.get_mut(id) else {
            return;
        };
        let Some(w) = o.slot.as_mut().filter(|w| w.role == *role) else {
            return;
        };
        match e {
            layer::Event::Configure {
                serial,
                width,
                height,
            } => {
                role.ack_configure(serial);
                let mut mode = o.mode;
                if o.rotated {
                    mode.swap(0, 1)
                }
                let logical = [width, height];
                let mut size = [0; 2];
                for i in 0..2 {
                    size[i] = if logical[i] > 0 {
                        logical[i]
                    } else {
                        mode[i].max(0) as u32 / o.scale as u32
                    };
                }
                if size.contains(&0) {
                    s.fault = Some("Output has no usable configure/mode dimensions.".into());
                    return;
                }
                w.size = Some(size);
            }
            layer::Event::Closed => {
                o.slot.take();
                s.fault = Some("Compositor closed background surface; stopped.".into());
            }
            _ => {}
        }
    }
}
impl Dispatch<wl_callback::WlCallback, (u32, wl_surface::WlSurface)> for State {
    fn event(
        s: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        d: &(u32, wl_surface::WlSurface),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let Some(w) = s
            .outputs
            .get_mut(&d.0)
            .and_then(|o| o.slot.as_mut())
            .filter(|w| w.wl == d.1)
        {
            w.frame_ready = true;
        }
    }
}

fn selected(c: &Config, id: &str) -> bool {
    c.monitors.is_empty() || c.monitors.iter().any(|v| v == id)
}

impl State {
    fn hosts(&mut self, q: &QueueHandle<Self>, cfg: &Config) -> Result<(), String> {
        let compositor = &self
            .compositor
            .as_ref()
            .ok_or("Wayland compositor v3 unavailable")?
            .1;
        let shell=&self.shell.as_ref().ok_or("Compositor has no zwlr_layer_shell_v1. No wallpaper window created; Preview remains available.")?.1;
        for (id, o) in self.outputs.iter_mut() {
            if !o.ready {
                continue;
            }
            if !selected(cfg, &o.id) {
                drop(o.slot.take());
                continue;
            }
            if o.slot.is_some() {
                continue;
            }
            let wl = compositor.create_surface(q, ());
            let region = compositor.create_region(q, ());
            // A NULL region means *the whole surface*. An actual empty region is essential.
            wl.set_input_region(Some(&region));
            region.destroy();
            let role = shell.get_layer_surface(
                &wl,
                Some(&o.proxy),
                shell::Layer::Background,
                "voideye-background".into(),
                q,
                *id,
            );
            role.set_anchor(
                layer::Anchor::Top
                    | layer::Anchor::Bottom
                    | layer::Anchor::Left
                    | layer::Anchor::Right,
            );
            role.set_keyboard_interactivity(layer::KeyboardInteractivity::None);
            role.set_exclusive_zone(-1); // fill beneath panels; do not reserve their space
            role.set_size(0, 0);
            wl.commit(); // bare commit only. Await and ACK configure before first buffer.
            o.slot = Some(Surface {
                gpu: None,
                role,
                wl,
                size: None,
                frame_ready: true,
                next: Instant::now(),
            });
        }
        Ok(())
    }
}

fn poll_inputs(
    fd: i32,
    leased: bool,
    writable: bool,
    timeout: Duration,
) -> io::Result<(bool, bool)> {
    let mut p = [
        libc::pollfd {
            fd,
            events: libc::POLLIN | if writable { libc::POLLOUT } else { 0 },
            revents: 0,
        },
        libc::pollfd {
            fd: if leased { libc::STDIN_FILENO } else { -1 },
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    // Both borrowed descriptors stay open throughout this call, and only the active 2 entries are exposed.
    if unsafe {
        libc::poll(
            p.as_mut_ptr(),
            2,
            timeout.as_nanos().div_ceil(1_000_000).min(250) as i32,
        )
    } < 0
    {
        let e = io::Error::last_os_error();
        if e.kind() == io::ErrorKind::Interrupted {
            return Ok((false, false));
        }
        return Err(e);
    }
    let bad = libc::POLLHUP | libc::POLLERR | libc::POLLNVAL;
    if p[0].revents & bad != 0 {
        return Err(io::Error::new(
            io::ErrorKind::BrokenPipe,
            "Wayland display disconnected",
        ));
    }
    // Lease has no command messages. EOF or any byte on private controller pipe requests a clean stop.
    Ok((
        p[0].revents & libc::POLLIN != 0,
        p[1].revents & (bad | libc::POLLIN) != 0,
    ))
}

pub(super) fn run(dir: PathBuf, duration: Option<Duration>) -> Result<(), String> {
    // KWin places a background surface on the same unordered desktop layer as Plasma.
    // Use the user-selected wallpaper *inside* the real containment by default. Never
    // cover its icons or replace it with an overlay if that plugin isn't installed.
    if std::env::var("VOIDEYE_WLR_BACKGROUND").as_deref() != Ok("1") {
        return crate::gnome::run_plasma(dir, duration).map_err(|why| format!(
            "KDE Plasma: choose VoidEye as the primary desktop wallpaper type, then press Start. The optional module is in kde/ (see KDE_WAYLAND.md). {why}"
        ));
    }
    let c = Connection::connect_to_env().map_err(err)?;
    let mut queue = c.new_event_queue();
    let q = queue.handle();
    let reg = c.display().get_registry(&q, ());
    let mut state = State::default();
    queue.roundtrip(&mut state).map_err(err)?;
    // wl_output v2+ publishes coherent state at done; initial bind requests were created in registry dispatch.
    queue.roundtrip(&mut state).map_err(err)?;
    let mut cfg = Store::open(dir.clone()).config();
    config::validate(&mut cfg);
    let mut key = shader_key(&cfg)?;
    let mut previous = stamp(&dir);
    let mut next_cfg = Instant::now();
    let power = SessionPower::new();
    // Linux ships the Vulkan shader path. Probing GLES as well can panic inside
    // EGL on a pure Wayland / lavapipe system, even when Vulkan is available.
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let leased = std::env::var("VOIDEYE_CONTROL_PIPE").as_deref() == Ok("1");
    let started = Instant::now();
    let mut first = None;
    let mut presented = 0u64;
    eprintln!("Wayland background: no global cursor/click access; desktop input remains with the compositor.");
    loop {
        queue.dispatch_pending(&mut state).map_err(err)?;
        if let Some(f) = state.fault.take() {
            return Err(f);
        }
        let now = Instant::now();
        if now >= next_cfg {
            next_cfg = now + Duration::from_millis(450);
            let fresh = stamp(&dir);
            if previous != fresh {
                previous = fresh;
                let store = Store::open(dir.clone());
                if store.warning.is_none() {
                    let mut next = store.config();
                    config::validate(&mut next);
                    let candidate = if let Some(id) = next
                        .eye_pack
                        .as_deref()
                        .filter(|id| crate::shader::linux_packs::is_local(id))
                    {
                        crate::shader::linux_packs::checked(id, |k| {
                            for w in state
                                .outputs
                                .values_mut()
                                .filter_map(|o| o.slot.as_mut())
                                .filter_map(|s| s.gpu.as_mut())
                            {
                                w.check_shader(k)?;
                            }
                            Ok(())
                        })
                    } else {
                        shader_key(&next)
                    };
                    match candidate {
                        Ok(k) => {
                            let changed = next.design_key() != cfg.design_key();
                            cfg = next;
                            key = k;
                            if changed {
                                for w in state
                                    .outputs
                                    .values_mut()
                                    .filter_map(|o| o.slot.as_mut())
                                    .filter_map(|w| w.gpu.as_mut())
                                {
                                    w.reset()
                                }
                            }
                        }
                        Err(e) => eprintln!("{e}; previous wallpaper kept"),
                    }
                }
            }
        }
        state.hosts(&q, &cfg)?;
        let count = state.outputs.values().filter(|o| o.slot.is_some()).count();
        let budget = power.snapshot();
        let mut wake = (now + Duration::from_millis(250)).min(next_cfg);
        for (&id, o) in state.outputs.iter_mut() {
            let Some(w) = o.slot.as_mut() else { continue };
            let Some(logical) = w.size else { continue };
            if !w.frame_ready {
                continue;
            }
            if budget.paused(cfg.gaming_mode, false) {
                if let Some(g) = w.gpu.as_mut() {
                    g.forget_time(now)
                }
                continue;
            }
            if w.next > now {
                wake = wake.min(w.next);
                continue;
            }
            let scale = o.scale;
            let size = [
                logical[0]
                    .checked_mul(scale as u32)
                    .ok_or("Wayland width overflow")?,
                logical[1]
                    .checked_mul(scale as u32)
                    .ok_or("Wayland height overflow")?,
            ];
            if w.gpu.is_none() {
                w.gpu = Some(gpu::Output::new(
                    &instance,
                    c.clone(),
                    w.wl.clone(),
                    &o.id,
                    key,
                )?);
            }
            let g = w.gpu.as_mut().unwrap();
            let hz = budget.cap_fps(cfg.fps_limit).clamp(1, 240);
            if g.draw(size, scale, &cfg, key, count, hz, || {
                w.wl.frame(&q, (id, w.wl.clone()));
            })? {
                w.frame_ready = false;
                presented += 1;
                first.get_or_insert(now);
            }
            w.next = now + Duration::from_secs_f64(1.0 / g.rate(hz, count) as f64);
            wake = wake.min(w.next);
        }
        if let Some(limit) = duration {
            if let Some(begin) = first {
                if now.duration_since(begin) >= limit {
                    break;
                }
                wake = wake.min(begin + limit);
            } else if started.elapsed() > Duration::from_secs(20) {
                return Err("Timed background test presented no frames (unconfigured, paused or no selected outputs).".into());
            }
        } else if presented == 0
            && started.elapsed() > Duration::from_secs(20)
            && !budget.paused(cfg.gaming_mode, false)
        {
            return Err(
                "No selected Wayland output configured or rendered within 20 seconds.".into(),
            );
        }
        let Some(read) = queue.prepare_read() else {
            continue;
        };
        let writable = match c.flush() {
            Ok(()) => false,
            Err(wayland_client::backend::WaylandError::Io(e))
                if e.kind() == io::ErrorKind::WouldBlock =>
            {
                true
            }
            Err(e) => return Err(err(e)),
        };
        let (ready, stop) = poll_inputs(
            c.as_fd().as_raw_fd(),
            leased,
            writable,
            wake.saturating_duration_since(Instant::now()),
        )
        .map_err(err)?;
        if stop {
            drop(read);
            break;
        }
        if ready {
            match read.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(e))
                    if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(err(e)),
            }
        }
    }
    drop(state);
    drop(reg);
    let _ = c.flush();
    println!("Wayland background presented frames={presented}");
    Ok(())
}
use std::os::fd::AsFd;
