//! A single wait wakes for the earliest frame, UI, save, recovery, or exit deadline.
use super::Runtime;
use std::time::Instant;

pub(super) fn ms_until(deadline: Instant, now: Instant) -> u32 {
    let d = deadline.saturating_duration_since(now);
    d.as_millis()
        .saturating_add(u128::from(d.subsec_nanos() % 1_000_000 != 0))
        .min(u32::MAX as u128) as u32
}

impl Runtime {
    pub(super) fn wait_for_work(
        &self,
        now: Instant,
        stats_at: Instant,
        until: Option<Instant>,
        inactive: bool,
        allow_ui: bool,
    ) {
        let mut timeout = self
            .performance
            .next_wait_ms(now)
            .min(ms_until(stats_at, now));
        if !inactive {
            timeout = timeout.min(ms_until(self.surfaces.health_at, now));
            if allow_ui {
                if self.ui.catalog_visible() && self.ui.next_card().is_some() {
                    timeout = timeout.min(8);
                }
                if let Some(t) = self.settings_preview.deadline() {
                    timeout = timeout.min(ms_until(t, now));
                }
            }
            if let Some(t) = self.surfaces.rebuild_at {
                timeout = timeout.min(ms_until(t, now));
            }
        }
        if let Some(t) = self.save_at {
            timeout = timeout.min(ms_until(t, now));
        }
        if let Some(t) = until {
            timeout = timeout.min(ms_until(t, now));
        }
        // Never spin on a rounded-down fractional remainder or a burst of missed deadlines.
        self.desktop.wait(timeout.max(1));
    }
}
