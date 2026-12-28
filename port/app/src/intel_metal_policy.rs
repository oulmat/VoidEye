//! Timing/ownership policy for Intel macOS Metal wallpaper only. Shared pure
//! tests run on other platforms; no runtime behavior changes there.
use std::time::Duration;

pub(crate) const DRAIN_BUDGET: Duration = Duration::from_millis(3000);
pub(crate) const EXIT_WATCHDOG: Duration = Duration::from_millis(4200);
pub(crate) const CONTROLLER_STOP: Duration = Duration::from_millis(4450);
pub(crate) const CONTROLLER_KILL_REAP: Duration = Duration::from_millis(300);
pub(crate) const APPKIT_TURN: Duration = Duration::from_millis(36);

/// Only a positively identified hosted/paravirtual Metal adapter gets the
/// existing low-cost renderer policy. Physical Intel/AMD Macs keep full size.
pub(crate) fn paravirtual_adapter(name: &str) -> bool {
    name.starts_with("Apple Paravirtual")
}

/// WGPU queue-empty alone does not cover Metal HAL's separate Present
/// command buffer. The explicit empty submit immediately after Present and
/// its completion callback must also have retired.
pub(crate) fn frame_retired(queue_empty: bool, fenced_callback: Option<bool>) -> bool {
    queue_empty && fenced_callback.unwrap_or(true)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DrainDecision {
    Ready,
    Wait,
    Failed,
}

pub(crate) fn drain_decision(
    pending: usize,
    withdrawn: bool,
    elapsed_eof: Duration,
    elapsed_withdrawal: Duration,
) -> DrainDecision {
    if elapsed_eof >= DRAIN_BUDGET {
        // Reserve time for active-loop resource release under the hard EOF
        // watchdog. Late proof cannot be represented as bounded success.
        DrainDecision::Failed
    } else if pending == 0 && withdrawn && elapsed_withdrawal >= APPKIT_TURN {
        DrainDecision::Ready
    } else {
        DrainDecision::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completion_needs_real_queue_and_tail_fence() {
        for empty in [true, false] {
            for callback in [true, false] {
                assert_eq!(frame_retired(empty, Some(callback)), empty && callback);
            }
            assert_eq!(frame_retired(empty, None), empty);
        }
    }
    #[test]
    fn drain_needs_eof_fence_and_withdrawal_and_appkit_turn() {
        assert_eq!(
            drain_decision(0, true, APPKIT_TURN, APPKIT_TURN),
            DrainDecision::Ready
        );
        assert_eq!(
            drain_decision(
                1,
                true,
                DRAIN_BUDGET - Duration::from_millis(1),
                APPKIT_TURN
            ),
            DrainDecision::Wait
        );
        assert_eq!(
            drain_decision(1, true, DRAIN_BUDGET, DRAIN_BUDGET),
            DrainDecision::Failed
        );
        assert_eq!(
            drain_decision(0, false, DRAIN_BUDGET, DRAIN_BUDGET),
            DrainDecision::Failed
        );
        assert_eq!(
            drain_decision(0, true, DRAIN_BUDGET, DRAIN_BUDGET),
            DrainDecision::Failed
        );
        assert_eq!(
            drain_decision(0, true, Duration::from_millis(1), Duration::from_millis(1)),
            DrainDecision::Wait
        );
        assert_eq!(
            drain_decision(
                0,
                true,
                Duration::from_millis(80),
                Duration::from_millis(80)
            ),
            DrainDecision::Ready
        );
    }
    #[test]
    fn budgets_allow_gpu_and_appkit_teardown_within_strict_5s_lease() {
        assert!(DRAIN_BUDGET + APPKIT_TURN < EXIT_WATCHDOG);
        assert!(EXIT_WATCHDOG < CONTROLLER_STOP);
        assert!(CONTROLLER_STOP + CONTROLLER_KILL_REAP < Duration::from_secs(5));
    }
    #[test]
    fn only_known_paravirtual_adapter_uses_reduced_quality() {
        assert!(paravirtual_adapter("Apple Paravirtual device"));
        assert!(!paravirtual_adapter("Intel Iris Plus Graphics"));
        assert!(!paravirtual_adapter("AMD Radeon Pro 5500M"));
        assert!(!paravirtual_adapter("Apple M2"));
        assert!(!paravirtual_adapter(""));
    }
}
