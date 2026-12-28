#!/usr/bin/env python3
"""Synthetic format/packaging tests, not a Metal/desktop smoke test."""
from pathlib import Path
import os
import platform
import plistlib
import struct
import subprocess
import sys
import tempfile
import unittest
from package_macos import CPU, HELPER_PATH, HELPER_ID, LOGIN_PATH, LOGIN_ID, bundle, minimum_os, verify_signed_bundle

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
        packs = self.dst/"Contents/Resources/pack-tools"
        for name in ("prepare_linux_pack.py", "LINUX_EYE_PACKS.md", "neon-seam/manifest.json",
                     "neon-seam/eye.hlsl", "neon-seam/portable.vpack"):
            self.assertTrue((packs/name).is_file(), name)
        self.assertEqual((packs/"neon-seam/portable.vpack").read_bytes()[:8], b"VEYEPAK1")
        self.assertEqual(info["LSMinimumSystemVersion"],"12.1.0")
        helper = self.dst / HELPER_PATH / "Contents"
        agent_info = plistlib.loads((helper / "Info.plist").read_bytes())
        self.assertEqual(agent_info["CFBundleIdentifier"], HELPER_ID)
        self.assertIs(agent_info["LSUIElement"], True)
        self.assertNotEqual(info["CFBundleIdentifier"], agent_info["CFBundleIdentifier"])
        self.assertEqual((helper / "MacOS/voideye-port").read_bytes(), self.binary.read_bytes())
        self.assertTrue(os.access(helper / "MacOS/voideye-port", os.X_OK))
        login = self.dst / LOGIN_PATH / "Contents"
        login_info = plistlib.loads((login / "Info.plist").read_bytes())
        self.assertEqual(login_info["CFBundleIdentifier"], LOGIN_ID)
        self.assertIs(login_info["LSUIElement"], True)
        self.assertNotEqual(login_info["CFBundleIdentifier"], agent_info["CFBundleIdentifier"])
        self.assertEqual((login / "MacOS/voideye-port").read_bytes(), self.binary.read_bytes())
        self.assertTrue(os.access(login / "MacOS/voideye-port", os.X_OK))
        self.assertTrue((login / "Resources/LICENSE").is_file())
        with self.assertRaises(ValueError):
            bundle(self.binary, self.dst, "arm64")

    @unittest.skipUnless(sys.platform == "darwin", "requires actual Apple codesign and ditto")
    def test_native_signed_zip_cli_and_tamper(self):
        arch = platform.machine()
        self.assertIn(arch, CPU)
        src = Path(self.tmp.name) / "main.c"
        src.write_text("int main(void) { return 0; }\n", encoding="ascii")
        subprocess.run(["/usr/bin/xcrun", "clang", "-arch", arch, str(src), "-o", str(self.binary)],
                       check=True, timeout=60)
        script = Path(__file__).with_name("package_macos.py")
        zip_path = self.dst.with_suffix(".zip")
        args = [sys.executable, "-B", str(script), str(self.binary), str(self.dst),
                "--arch", arch, "--zip", str(zip_path)]
        result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                text=True, timeout=180)
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn("ZIP round trip: PASS", result.stdout)
        self.assertIn("Signature=adhoc", result.stdout)
        self.assertIn("Apple notarization: absent", result.stdout)
        self.assertTrue(zip_path.is_file())
        self.assertTrue((self.dst / "Contents/_CodeSignature/CodeResources").is_file())
        self.assertTrue((self.dst / HELPER_PATH / "Contents/_CodeSignature/CodeResources").is_file())
        self.assertTrue((self.dst / LOGIN_PATH / "Contents/_CodeSignature/CodeResources").is_file())
        # Refuse to overwrite the verified archive or app.
        original_zip = zip_path.read_bytes()
        again = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               text=True, timeout=30)
        self.assertNotEqual(again.returncode, 0)
        self.assertEqual(zip_path.read_bytes(), original_zip)
        # Real codesign must detect a modified signed resource after extraction.
        extracted = Path(self.tmp.name) / "tamper-test"
        extracted.mkdir()
        subprocess.run(["/usr/bin/ditto", "-x", "-k", str(zip_path), str(extracted)],
                       check=True, timeout=60)
        restored = extracted / self.dst.name
        verify_signed_bundle(restored, arch)
        (restored / "Contents/Resources/LICENSE").write_text("intentionally invalid sealed resource")
        with self.assertRaisesRegex(ValueError, "codesign failed"):
            verify_signed_bundle(restored, arch)
        helper_tamper = Path(self.tmp.name) / "helper-tamper-test"
        helper_tamper.mkdir()
        subprocess.run(["/usr/bin/ditto", "-x", "-k", str(zip_path), str(helper_tamper)],
                       check=True, timeout=60)
        modified_helper = helper_tamper / self.dst.name
        (modified_helper / HELPER_PATH / "Contents/Resources/LICENSE").write_text("intentionally invalid helper resource")
        with self.assertRaisesRegex(ValueError, "codesign failed"):
            verify_signed_bundle(modified_helper, arch)
        login_tamper = Path(self.tmp.name) / "login-tamper-test"
        login_tamper.mkdir()
        subprocess.run(["/usr/bin/ditto", "-x", "-k", str(zip_path), str(login_tamper)],
                       check=True, timeout=60)
        modified_login = login_tamper / self.dst.name
        (modified_login / LOGIN_PATH / "Contents/Resources/LICENSE").write_text("intentionally invalid login resource")
        with self.assertRaisesRegex(ValueError, "codesign failed"):
            verify_signed_bundle(modified_login, arch)
        # Regression from the physical M-series Mac: the bundle's embedded
        # signature required a resource seal that the prior ZIP was missing.
        missing_dir = Path(self.tmp.name) / "missing-seal-test"
        missing_dir.mkdir()
        subprocess.run(["/usr/bin/ditto", "-x", "-k", str(zip_path), str(missing_dir)],
                       check=True, timeout=60)
        missing_app = missing_dir / self.dst.name
        (missing_app / "Contents/_CodeSignature/CodeResources").unlink()
        with self.assertRaisesRegex(ValueError, "missing/invalid signed bundle file"):
            verify_signed_bundle(missing_app, arch)
        broken = subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", str(missing_app)],
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=30)
        self.assertNotEqual(broken.returncode, 0)

    @unittest.skipIf(sys.platform == "darwin", "native signing is tested separately")
    def test_signed_cli_cannot_claim_signature_without_macos(self):
        self.binary.write_bytes(fixture())
        zip_path = self.dst.with_suffix(".zip")
        result = subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("package_macos.py")),
                                 str(self.binary), str(self.dst), "--arch", "arm64", "--zip", str(zip_path)],
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=30)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("requires native macOS", result.stdout)
        self.assertFalse(self.dst.exists())
        self.assertFalse(zip_path.exists())

if __name__ == "__main__":
    unittest.main()
