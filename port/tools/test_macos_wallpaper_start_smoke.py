#!/usr/bin/env python3
"""Regression for strict lease-test outcome reporting (no desktop needed)."""
from collections import deque
import subprocess
import unittest
from unittest.mock import Mock
from macos_wallpaper_start_smoke import Owned, LEASE_MARKERS, LEASE_EOF

def fixture(status=0, markers=LEASE_MARKERS, timeout=False):
    owned=object.__new__(Owned)
    owned.proc=Mock()
    owned.proc.stdin=Mock()
    owned.proc.wait.return_value=status
    if timeout:
        owned.proc.wait.side_effect=subprocess.TimeoutExpired("owned-test-child",5)
    owned.thread=Mock()
    owned.markers=set(markers)
    owned.tail=deque(["native staging evidence",LEASE_EOF],maxlen=80)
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
        owned=fixture(markers=[LEASE_EOF],timeout=True)
        with self.assertRaisesRegex(RuntimeError,"did not exit within 5s") as ctx:
            owned.close_lease()
        self.assertIn("native staging evidence",str(ctx.exception))
        self.assertIn(LEASE_EOF,str(ctx.exception))
        owned.proc.stdin.close.assert_called_once()

    def test_nonzero_exit_is_failure(self):
        with self.assertRaisesRegex(RuntimeError,"exited unsuccessfully"):
            fixture(status=1).close_lease()

if __name__=="__main__":
    unittest.main()
