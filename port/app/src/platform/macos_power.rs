//! Native power hints and a conservative render gate. Independent native
//! attachment and GPU safety checks MUST continue while rendering is paused.
use std::time::{Duration, Instant};

const SESSION_INACTIVE: u32 = 1 << 0;
const LOGIN_WINDOW: u32 = 1 << 1;
const SYSTEM_SLEEP: u32 = 1 << 2;
const ON_BATTERY: u32 = 1 << 3;
const LOW_POWER: u32 = 1 << 4;
const DISPLAY_ASLEEP: u32 = 1 << 0;
const WINDOW_COVERED: u32 = 1 << 1;
const BATTERY_FPS: u32 = 15;
// Round upwards so unsolicited AppKit redraw events cannot exceed 15/s.
const ECONOMY_FRAME: Duration =
    Duration::from_nanos(1_000_000_000_u64.div_ceil(BATTERY_FPS as u64));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Snapshot(u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OutputHints(u32);
impl OutputHints {
    #[cfg(target_os = "macos")]
    pub(crate) fn sleeping(self) -> bool {
        self.0 & DISPLAY_ASLEEP != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PauseReason {
    SessionInactive,
    LoginWindow,
    SystemSleep,
    DisplaySleep,
    Covered,
}
impl PauseReason {
    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::SessionInactive => "inactive session",
            Self::LoginWindow => "login window",
            Self::SystemSleep => "system sleep",
            Self::DisplaySleep => "display asleep",
            Self::Covered => "own wallpaper fully occluded",
        }
    }
}

impl Snapshot {
    pub(crate) fn economical(self) -> bool {
        self.0 & (ON_BATTERY | LOW_POWER) != 0
    }
    pub(crate) fn cap_fps(self, rate: u32) -> u32 {
        if self.economical() {
            rate.min(BATTERY_FPS)
        } else {
            rate
        }
    }
    pub(crate) fn pause_reason(
        self,
        output: OutputHints,
        gaming_mode: bool,
        verified: bool,
    ) -> Option<PauseReason> {
        if self.0 & SESSION_INACTIVE != 0 {
            Some(PauseReason::SessionInactive)
        } else if self.0 & LOGIN_WINDOW != 0 {
            Some(PauseReason::LoginWindow)
        } else if self.0 & SYSTEM_SLEEP != 0 {
            Some(PauseReason::SystemSleep)
        } else if output.0 & DISPLAY_ASLEEP != 0 {
            Some(PauseReason::DisplaySleep)
        } else if gaming_mode && verified && output.0 & WINDOW_COVERED != 0 {
            // Pending transparent staging is intentionally invisible; that
            // does not prove a game covers it. Existing Winit occlusion also
            // skips entirely invisible surfaces (including with option off).
            Some(PauseReason::Covered)
        } else {
            None
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct OutputGate {
    reason: Option<PauseReason>,
    economical: bool,
    last_submitted: Option<Instant>,
}
impl OutputGate {
    /// Returns true on a pause/resume transition (or changed pause cause).
    pub(crate) fn update(
        &mut self,
        snap: Snapshot,
        hints: OutputHints,
        gaming_mode: bool,
        verified: bool,
    ) -> bool {
        let next = snap.pause_reason(hints, gaming_mode, verified);
        let changed = next != self.reason;
        self.reason = next;
        self.economical = snap.economical();
        changed
    }
    pub(crate) fn reason(&self) -> Option<PauseReason> {
        self.reason
    }
    pub(crate) fn can_render(&self) -> bool {
        self.reason.is_none()
    }
    pub(crate) fn frame_due(&self, now: Instant) -> bool {
        self.can_render()
            && (!self.economical
                || self
                    .last_submitted
                    .is_none_or(|t| now.saturating_duration_since(t) >= ECONOMY_FRAME))
    }
    #[cfg(target_os = "macos")]
    pub(crate) fn economy_deadline(&self) -> Option<Instant> {
        if self.economical {
            self.last_submitted.map(|t| t + ECONOMY_FRAME)
        } else {
            None
        }
    }
    pub(crate) fn submitted(&mut self, now: Instant) {
        self.last_submitted = Some(now);
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use std::ffi::c_void;
    use winit::window::Window;
    extern "C" {
        fn ve_mac_power_begin() -> i32;
        fn ve_mac_power_snapshot() -> u32;
        fn ve_mac_power_output(view: *mut c_void) -> u32;
    }
    pub(crate) fn begin() {
        // Main event loop only. Failed notifications do not grant any
        // permission or weaken attachment checks; polling remains available.
        if unsafe { ve_mac_power_begin() } == 0 {
            eprintln!(
                "macOS wallpaper power: workspace notifications unavailable; polling current hints"
            );
        }
    }
    pub(crate) fn snapshot() -> Snapshot {
        Snapshot(unsafe { ve_mac_power_snapshot() })
    }
    pub(crate) fn output(window: &Window) -> OutputHints {
        OutputHints(
            super::super::macos::with_view(window, |view| unsafe { ve_mac_power_output(view) })
                .unwrap_or(0),
        )
    }
}
#[cfg(target_os = "macos")]
pub(crate) use native::{begin, output, snapshot};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn occlusion_requires_verified_attachment_and_enabled_mode() {
        for verified in [false, true] {
            for gaming in [false, true] {
                assert_eq!(
                    Snapshot::default().pause_reason(OutputHints(WINDOW_COVERED), gaming, verified),
                    (verified && gaming).then_some(PauseReason::Covered),
                );
            }
        }
        assert_eq!(
            Snapshot::default().pause_reason(OutputHints(0), true, true),
            None
        );
    }
    #[test]
    fn lock_session_and_sleep_independent_of_game_option() {
        for gaming in [false, true] {
            for verified in [false, true] {
                assert_eq!(
                    Snapshot(SESSION_INACTIVE).pause_reason(OutputHints(0), gaming, verified),
                    Some(PauseReason::SessionInactive)
                );
                assert_eq!(
                    Snapshot(LOGIN_WINDOW).pause_reason(OutputHints(0), gaming, verified),
                    Some(PauseReason::LoginWindow)
                );
                assert_eq!(
                    Snapshot(SYSTEM_SLEEP).pause_reason(OutputHints(0), gaming, verified),
                    Some(PauseReason::SystemSleep)
                );
                assert_eq!(
                    Snapshot::default().pause_reason(OutputHints(DISPLAY_ASLEEP), gaming, verified),
                    Some(PauseReason::DisplaySleep)
                );
            }
        }
    }
    #[test]
    fn battery_is_a_cap_and_low_power_on_ac_also_conserves() {
        for fps in [1, 8, 15, 60, 120, 240] {
            for bits in [ON_BATTERY, LOW_POWER, ON_BATTERY | LOW_POWER] {
                assert_eq!(Snapshot(bits).cap_fps(fps), fps.min(BATTERY_FPS));
            }
            assert_eq!(Snapshot::default().cap_fps(fps), fps);
        }
    }
    #[test]
    fn paused_output_never_draws_even_when_redraw_is_unsolicited() {
        let now = Instant::now();
        let mut a = OutputGate::default();
        let mut b = OutputGate::default();
        assert!(a.update(Snapshot::default(), OutputHints(WINDOW_COVERED), true, true));
        assert!(b.update(Snapshot::default(), OutputHints(DISPLAY_ASLEEP), true, true));
        for n in [0, 100, 1000] {
            assert!(!a.frame_due(now + Duration::from_millis(n)));
            assert!(!b.frame_due(now + Duration::from_millis(n)));
        }
        assert!(a.update(Snapshot::default(), OutputHints(0), true, true));
        assert!(a.frame_due(now));
        assert!(!b.frame_due(now));
    }
    #[test]
    fn unsolicited_battery_redraws_obey_actual_submission_time() {
        let t = Instant::now();
        let mut gate = OutputGate::default();
        gate.update(Snapshot(ON_BATTERY), OutputHints(0), true, true);
        assert!(gate.frame_due(t));
        gate.submitted(t);
        assert!(!gate.frame_due(t + Duration::from_millis(1)));
        assert!(!gate.frame_due(t + ECONOMY_FRAME - Duration::from_nanos(1)));
        assert!(gate.frame_due(t + ECONOMY_FRAME));
        gate.update(Snapshot::default(), OutputHints(0), true, true);
        assert!(gate.frame_due(t + Duration::from_millis(1)));
    }
    #[test]
    fn explicit_unlock_and_resume_do_not_reset_the_battery_guard() {
        let t = Instant::now();
        let mut gate = OutputGate::default();
        gate.update(Snapshot(ON_BATTERY), OutputHints(0), true, true);
        gate.submitted(t);
        assert!(gate.update(
            Snapshot(ON_BATTERY | LOGIN_WINDOW),
            OutputHints(0),
            true,
            true
        ));
        assert!(!gate.frame_due(t + Duration::from_millis(10)));
        assert!(gate.update(Snapshot(ON_BATTERY), OutputHints(0), true, true));
        assert!(!gate.frame_due(t + Duration::from_millis(20)));
        assert!(gate.frame_due(t + ECONOMY_FRAME));
        assert!(!gate.update(Snapshot(ON_BATTERY), OutputHints(0), true, true));
        assert_eq!(gate.reason(), None);
        assert!(PauseReason::LoginWindow.description().contains("login"));
    }
}
