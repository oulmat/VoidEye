//! A private worker owns its optional system-bus connection. No subprocess
//! polling, permission requests, user-bus injection, or IPC on the render thread.
use super::{Hint, Snapshot};
use libloading::Library;
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    fs,
    path::Path,
    ptr::{self, NonNull},
    sync::{
        atomic::{AtomicU8, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

struct Bus {
    // All function pointers below are valid until this library is dropped.
    _library: Library,
    handle: NonNull<c_void>,
    get_bool: GetProperty,
    unref: Unref,
}
type Open = unsafe extern "C" fn(*mut *mut c_void) -> c_int;
type Unref = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type SetTimeout = unsafe extern "C" fn(*mut c_void, u64) -> c_int;
type GetProperty = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *const c_char,
    *const c_char,
    *const c_char,
    *mut c_void,
    c_char,
    *mut c_void,
) -> c_int;
impl Bus {
    fn open() -> Option<Self> {
        // SAFETY: stable exported sd-bus C API. A fresh connection is private
        // to the worker thread; all calls are synchronous and arguments live
        // until they return. No callback or pointer into released memory.
        unsafe {
            let lib = Library::new("libsystemd.so.0").ok()?;
            let open: Open = *lib.get(b"sd_bus_open_system\0").ok()?;
            let unref: Unref = *lib.get(b"sd_bus_unref\0").ok()?;
            let get_bool: GetProperty = *lib.get(b"sd_bus_get_property_trivial\0").ok()?;
            let timeout: SetTimeout = *lib.get(b"sd_bus_set_method_call_timeout\0").ok()?;
            let mut raw = ptr::null_mut();
            if open(&mut raw) < 0 {
                return None;
            }
            let handle = NonNull::new(raw)?;
            let bus = Self {
                _library: lib,
                handle,
                get_bool,
                unref,
            };
            if timeout(raw, 250_000) < 0 {
                return None;
            } // microseconds per method call
            Some(bus)
        }
    }
    fn boolean(&self, service: &CStr, path: &CStr, iface: &CStr, prop: &CStr) -> Option<bool> {
        let mut v: c_int = 0;
        // SAFETY: type 'b' uses C int in sd-bus; all four strings are NUL
        // terminated. Null error struct means no extended error/allocation.
        let rc = unsafe {
            (self.get_bool)(
                self.handle.as_ptr(),
                service.as_ptr(),
                path.as_ptr(),
                iface.as_ptr(),
                prop.as_ptr(),
                ptr::null_mut(),
                b'b' as c_char,
                (&mut v as *mut c_int).cast(),
            )
        };
        (rc >= 0).then_some(v != 0)
    }
    fn locked(&self) -> Option<bool> {
        self.boolean(
            c"org.freedesktop.login1",
            c"/org/freedesktop/login1/session/auto",
            c"org.freedesktop.login1.Session",
            c"LockedHint",
        )
    }
    fn on_battery(&self) -> Option<bool> {
        self.boolean(
            c"org.freedesktop.UPower",
            c"/org/freedesktop/UPower",
            c"org.freedesktop.UPower",
            c"OnBattery",
        )
    }
}
impl Drop for Bus {
    fn drop(&mut self) {
        unsafe {
            (self.unref)(self.handle.as_ptr());
        }
    }
}

fn sysfs_battery(root: &Path) -> Option<bool> {
    let mut known = false;
    for item in fs::read_dir(root).ok()?.flatten().take(128) {
        let dev = item.path();
        let read = |field: &str| {
            fs::read_to_string(dev.join(field))
                .ok()
                .map(|x| x.trim().to_owned())
        };
        if read("type").as_deref() != Some("Battery")
            || read("present").as_deref() == Some("0")
            || read("scope").as_deref() == Some("Device")
        {
            continue;
        }
        match read("status").as_deref() {
            Some("Discharging") => return Some(true),
            Some("Full" | "Charging" | "Not charging") => known = true,
            _ => {}
        }
    }
    known.then_some(false)
}

pub(crate) struct SessionPower {
    bits: Arc<AtomicU8>,
    // Dropping the sender wakes a sleeping worker; no process-shutdown join on D-Bus.
    _shutdown: mpsc::Sender<()>,
}
impl SessionPower {
    pub(crate) fn new() -> Self {
        let bits = Arc::new(AtomicU8::new(0));
        let out = bits.clone();
        let (tx, rx) = mpsc::channel();
        if let Err(e) = thread::Builder::new()
            .name("linux-power".into())
            .spawn(move || {
                let mut lock = Hint::default();
                let mut battery = Hint::default();
                let mut bus = None;
                let mut reconnect = Instant::now();
                let mut power_at = Instant::now();
                loop {
                    let now = Instant::now();
                    if bus.is_none() && now >= reconnect {
                        bus = Bus::open();
                        reconnect = now + Duration::from_secs(10);
                    }
                    let locked = bus.as_ref().and_then(Bus::locked);
                    if now >= power_at {
                        power_at = now + Duration::from_secs(10);
                        let value = bus.as_ref().and_then(Bus::on_battery);
                        let last_battery =
                            value.or_else(|| sysfs_battery(Path::new("/sys/class/power_supply")));
                        if locked.is_none() && value.is_none() {
                            bus = None;
                        }
                        battery.resolve(now, last_battery, Duration::from_secs(25));
                    }
                    let state = Snapshot {
                        locked: lock.resolve(now, locked, Duration::from_secs(8)),
                        battery: battery.resolve(now, None, Duration::from_secs(25)),
                    };
                    out.store(
                        (state.locked as u8) | ((state.battery as u8) << 1),
                        Ordering::Relaxed,
                    );
                    if !matches!(
                        rx.recv_timeout(Duration::from_secs(1)),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            })
        {
            eprintln!("Linux power hints unavailable: {e}");
        }
        Self {
            bits,
            _shutdown: tx,
        }
    }
    pub(crate) fn snapshot(&self) -> Snapshot {
        let b = self.bits.load(Ordering::Relaxed);
        Snapshot {
            locked: b & 1 != 0,
            battery: b & 2 != 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires linux_power_bus_smoke.py private D-Bus service"]
    fn private_system_bus_worker() {
        let state_path = std::env::var_os("VOIDEYE_PRIVATE_POWER_STATE")
            .expect("run with port/tools/linux_power_bus_smoke.py");
        let p = Path::new(&state_path);
        let write = |v: &str| {
            let tmp = p.with_extension("new");
            fs::write(&tmp, v).unwrap();
            fs::rename(tmp, p).unwrap();
        };
        let wait = |worker: &SessionPower, locked: bool, fps: u32| {
            let until = Instant::now() + Duration::from_secs(17);
            loop {
                let s = worker.snapshot();
                if s.paused(false, false) == locked && s.cap_fps(60) == fps {
                    break;
                }
                assert!(
                    Instant::now() < until,
                    "missing lock={locked}/rate={fps}: got {s:?}"
                );
                thread::sleep(Duration::from_millis(40));
            }
        };
        // Prove these are the two fixture services, not fail-open defaults.
        write("1 1");
        let worker = SessionPower::new();
        wait(&worker, true, 15);
        write("0 1");
        wait(&worker, false, 15);
        write("1 0");
        wait(&worker, true, 60);
        write("0 0");
        wait(&worker, false, 60);
    }

    #[test]
    fn sysfs_ignores_absent_and_peripheral_batteries() {
        let dir = std::env::temp_dir().join(format!(
            "voideye-power-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&dir).unwrap();
        let write = |dev: &str, field: &str, v: &str| {
            let d = dir.join(dev);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join(field), v).unwrap();
        };
        write("mouse", "type", "Battery");
        write("mouse", "scope", "Device");
        write("mouse", "status", "Discharging");
        write("bay", "type", "Battery");
        write("bay", "present", "0");
        write("bay", "status", "Discharging");
        assert_eq!(sysfs_battery(&dir), None);
        write("BAT0", "type", "Battery");
        write("BAT0", "status", "Charging");
        assert_eq!(sysfs_battery(&dir), Some(false));
        write("BAT1", "type", "Battery");
        write("BAT1", "status", "Discharging");
        assert_eq!(sysfs_battery(&dir), Some(true));
        fs::remove_dir_all(&dir).unwrap();
    }
}
