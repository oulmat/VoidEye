#!/usr/bin/env python3
"""Synthetic format/packaging tests, not a Metal/desktop smoke test."""
from pathlib import Path
import os
import plistlib
import struct
import tempfile
import unittest
from package_macos import CPU, bundle, minimum_os

def fixture(arch="arm64", platform=1, legacy=False):
    cmd = struct.pack("<IIII", 0x24, 16, 0x0C0100, 0x0D0000) if legacy else struct.pack("<6I",0x32,24,platform,0x0C0100,0x0D0000,0)
    return struct.pack("<8I",0xFEEDFACF,CPU[arch],0,2,1,len(cmd),0,0) + cmd

class PackageTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.binary = Path(self.tmp.name) / "thin-test-only"
        self.dst = Path(self.tmp.name) / "VoidEye.app"

    def test_correct_cpu_and_target(self):
        for arch in CPU:
            for legacy in (False, True):
                self.binary.write_bytes(fixture(arch, legacy=legacy))
                self.assertEqual(minimum_os(self.binary,arch),"12.1.0")

    def test_rejects_wrong_cpu_platform_and_truncated_binaries(self):
        for bad in [fixture("x86_64"), fixture(platform=2), fixture()[:-1], b"MZ"]:
            self.binary.write_bytes(bad)
            with self.assertRaises(ValueError):
                minimum_os(self.binary,"arm64")

    @unittest.skipUnless(os.name == "posix", "bundle layout and executable bit require POSIX")
    def test_bundle_layout_without_overwriting(self):
        self.binary.write_bytes(fixture())
        bundle(self.binary, self.dst, "arm64")
        info=plistlib.loads((self.dst/"Contents/Info.plist").read_bytes())
        target=self.dst/"Contents/MacOS"/info["CFBundleExecutable"]
        self.assertEqual(target.read_bytes(), self.binary.read_bytes())
        self.assertTrue(os.access(target,os.X_OK))
        self.assertTrue((self.dst/"Contents/Resources/LICENSE").is_file())
        self.assertEqual(info["LSMinimumSystemVersion"],"12.1.0")
        with self.assertRaises(ValueError):
            bundle(self.binary, self.dst, "arm64")

if __name__ == "__main__":
    unittest.main()
