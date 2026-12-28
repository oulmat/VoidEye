#!/usr/bin/env python3
"""Regression for strict lease-test outcome reporting (no desktop needed)."""
from collections import deque
from contextlib import redirect_stderr
import io
import subprocess
import threading
import unittest
from unittest.mock import Mock, patch
from macos_wallpaper_start_smoke import Owned, LEASE_MARKERS, LEASE_EOF, startup_limits, cleanup_limits, INTEL_RETIRED, INTEL_DRAINED, INTEL_RELEASED, PRESENT, READY, COMMIT, AGENT, one_start


def fixture(status=0, markers=LEASE_MARKERS, timeout=False, mode="--wallpaper", slow_intel=False):
    owned=object.__new__(Owned)
    owned.mode=mode
    owned.binary="/test/owned-child"
    owned.slow_intel=slow_intel
    owned.lease=mode=="--wallpaper"
    owned.proc=Mock()
    owned.proc.pid=1234
    owned.proc.stdin=Mock() if owned.lease else None
    if owned.proc.stdin:
        owned.proc.stdin.closed=False
    owned.proc.wait.return_value=status
    if timeout:
        owned.proc.wait.side_effect=subprocess.TimeoutExpired("owned-test-child",5)
    owned.thread=Mock()
    owned.markers=set(markers)
    owned.tail=deque(["native staging evidence",LEASE_EOF],maxlen=80)
    owned.lock=threading.Lock()
    return owned


class LeaseTest(unittest.TestCase):
    def test_requires_real_exit_and_all_markers(self):
        owned=fixture()
        owned.close_lease()
        owned.proc.stdin.close.assert_called_once()
        owned.proc.wait.assert_called_once_with(timeout=5)
        with self.assertRaisesRegex(RuntimeError,"without observed private lease teardown"):
            fixture(markers=[LEASE_EOF]).close_lease()

    def test_timeout_preserves_native_tail(self):
        owned=fixture(markers=[LEASE_EOF],timeout=True,slow_intel=True)
        with self.assertRaisesRegex(RuntimeError,"did not exit within 5s") as ctx:
            owned.close_lease()
        self.assertIn("native staging evidence",str(ctx.exception))
        self.assertIn(LEASE_EOF,str(ctx.exception))
        owned.proc.stdin.close.assert_called_once()
        owned.proc.wait.assert_called_once_with(timeout=5)

    def test_nonzero_exit_is_failure(self):
        with self.assertRaisesRegex(RuntimeError,"exited unsuccessfully"):
            fixture(status=1).close_lease()

    def test_intel_only_expands_startup_and_test_cleanup_not_lease(self):
        self.assertEqual(startup_limits(False),(10,8))
        self.assertEqual(cleanup_limits(False),(3,3))
        self.assertEqual(startup_limits(True),(30,40))
        self.assertEqual(cleanup_limits(True),(5,10))

    def test_cleanup_can_reap_after_sigkill_but_does_not_claim_lease_pass(self):
        owned=fixture(mode="--settings",slow_intel=True)
        owned.proc.poll.return_value=None
        owned.proc.wait.side_effect=[subprocess.TimeoutExpired("settings",5),-9]
        out=io.StringIO()
        with redirect_stderr(out):
            owned.cleanup()
        owned.proc.terminate.assert_called_once()
        owned.proc.kill.assert_called_once()
        self.assertEqual([x.kwargs["timeout"] for x in owned.proc.wait.call_args_list],[5,10])
        self.assertIn("forced exit reaped",out.getvalue())
        self.assertIn("not a lease PASS",out.getvalue())

    def test_settings_cleanup_failure_cannot_mask_primary_wallpaper_error(self):
        peer=fixture(mode="--settings",slow_intel=True)
        peer.proc.poll.return_value=None
        peer.proc.wait.side_effect=[subprocess.TimeoutExpired("settings",5),
                                    subprocess.TimeoutExpired("settings",10)]
        out=io.StringIO()
        with redirect_stderr(out), self.assertRaisesRegex(RuntimeError,"original wallpaper readiness failure"):
            with peer:
                raise RuntimeError("original wallpaper readiness failure")
        self.assertIn("Primary runtime failure, before cleanup of --settings",out.getvalue())
        self.assertIn("SECONDARY CLEANUP FAILURE (--settings)",out.getvalue())
        self.assertIn("native staging evidence",out.getvalue())
        self.assertIn("not reaped within 10s after SIGKILL",out.getvalue())

    def test_nested_wallpaper_and_settings_cleanup_both_preserve_primary(self):
        peer=fixture(mode="--settings",slow_intel=True)
        child=fixture(slow_intel=True)
        for obj in [peer,child]:
            obj.proc.poll.return_value=None
            obj.proc.wait.side_effect=[subprocess.TimeoutExpired("owned",5),
                                       subprocess.TimeoutExpired("owned",10)]
        out=io.StringIO()
        primary=RuntimeError("true wallpaper lease failure")
        with redirect_stderr(out):
            try:
                with peer, child:
                    raise primary
            except RuntimeError as err:
                self.assertIs(err,primary)
            else:
                self.fail("primary exception swallowed")
        self.assertIn("SECONDARY CLEANUP FAILURE (--wallpaper)",out.getvalue())
        self.assertIn("SECONDARY CLEANUP FAILURE (--settings)",out.getvalue())

    def test_successful_body_with_unreaped_settings_is_a_failure(self):
        peer=fixture(mode="--settings",slow_intel=True)
        peer.proc.poll.return_value=None
        peer.proc.wait.side_effect=[subprocess.TimeoutExpired("settings",5),
                                    subprocess.TimeoutExpired("settings",10)]
        with redirect_stderr(io.StringIO()), self.assertRaisesRegex(RuntimeError,"owned process cleanup failed"):
            with peer:
                pass

    def test_intel_requires_tail_retirement_and_arm_keeps_previous_behavior(self):
        for slow in [False,True]:
            child=Mock()
            child.__enter__=Mock(return_value=child)
            child.__exit__=Mock(return_value=False)
            child.snapshot.return_value=({READY,COMMIT,AGENT,PRESENT,INTEL_RETIRED,INTEL_DRAINED,INTEL_RELEASED}, [])
            with patch("macos_wallpaper_start_smoke.Owned",return_value=child), \
                 patch("macos_wallpaper_start_smoke.time.monotonic",side_effect=[0,2]), \
                 patch("builtins.print"):
                one_start("/owned", "/cfg", slow_intel=slow)
            required=[call.args[0] for call in child.wait_marker.call_args_list]
            self.assertEqual(required,[READY,INTEL_RETIRED] if slow else [READY])
            child.close_lease.assert_called_once()

    def test_intel_zero_exit_without_drain_proof_is_failure(self):
        child=Mock()
        child.__enter__=Mock(return_value=child)
        child.__exit__=Mock(return_value=False)
        child.snapshot.return_value=({READY,COMMIT,AGENT,PRESENT,INTEL_RETIRED}, [])
        child.diagnostic.return_value="observed test markers"
        with patch("macos_wallpaper_start_smoke.Owned",return_value=child), \
             patch("macos_wallpaper_start_smoke.time.monotonic",side_effect=[0,2]), \
             patch("builtins.print"), \
             self.assertRaisesRegex(RuntimeError,"without the real final Metal fence"):
            one_start("/owned", "/cfg", slow_intel=True)
        child.close_lease.assert_called_once()

    def test_peer_death_during_startup_fails_immediately(self):
        child=fixture(markers=[])
        child.proc.poll.return_value=None
        peer=Mock()
        peer.alive.side_effect=RuntimeError("peer exited")
        with self.assertRaisesRegex(RuntimeError,"peer exited"):
            child.wait_marker("READY",40,peer=peer)


if __name__=="__main__":
    unittest.main()
