#!/usr/bin/env python3
"""Offline verification of the pinned-artifact gate (no Apple tools required)."""
import io
import tempfile
from pathlib import Path
import unittest
import zipfile
from dataclasses import replace
from intel_runtime_retest import (
    Pin, PACKAGE, SUMS, QA, OLD_QA, REQUIRED_PRIOR, ARTIFACT_SHA256,
    sha, safe_inner_zip, validate_outer, validate_diff, validate_package_hash, verify_metadata
)

class GateTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.inner = self.root / "app.zip"
        with zipfile.ZipFile(self.inner, "w") as z:
            z.writestr("VoidEye.app/Contents/MacOS/voideye-port",b"fixture only")
        self.outer = self.root / "outer.zip"
        self.qa = "\n".join(REQUIRED_PRIOR) + "\n"
        self.out = self.root / "output"

    def envelope(self, *, extra=False, sum_digest=None, status=None):
        with zipfile.ZipFile(self.outer,"w") as z:
            z.write(self.inner, PACKAGE)
            z.writestr(SUMS,(sum_digest or sha(self.inner))+"  "+PACKAGE+"\n")
            z.writestr(QA,self.qa if status is None else status)
            if extra:
                z.writestr("../escape","bad")
        pin = replace(Pin(),digest=sha(self.outer))
        meta=dict(id=pin.artifact,name=pin.name,expired=False,digest="sha256:"+pin.digest,
                  workflow_run=dict(id=pin.run,head_sha=pin.source))
        return pin,meta

    def test_exact_package_preserved_and_original_status_not_claimed_as_new(self):
        pin,meta=self.envelope()
        self.assertEqual(validate_outer(self.outer,meta,self.out,pin),sha(self.inner))
        self.assertEqual((self.out/PACKAGE).read_bytes(),self.inner.read_bytes())
        self.assertEqual((self.out/OLD_QA).read_text(),self.qa)
        self.assertFalse((self.out/QA).exists())
        self.assertEqual(validate_package_hash(self.out),sha(self.inner))
        (self.out/PACKAGE).write_bytes(b"tamper")
        with self.assertRaisesRegex(ValueError,"SHA256SUMS"):
            validate_package_hash(self.out)

    def test_reject_expired_wrong_build_and_other_digest(self):
        pin,meta=self.envelope()
        for key,value in (("id",1),("expired",True),("name","latest"),("digest","sha256:"+"0"*64),
                          ("workflow_run",{"id":pin.run,"head_sha":"0"*40})):
            with self.assertRaisesRegex(ValueError,"metadata"):
                verify_metadata(dict(meta,**{key:value}),pin)
        with self.outer.open("ab") as f: f.write(b"x")
        with self.assertRaisesRegex(ValueError,"SHA-256"):
            validate_outer(self.outer,meta,self.out,pin)

    def test_reject_unexpected_members_and_inner_checksum(self):
        pin,meta=self.envelope(extra=True)
        with self.assertRaisesRegex(ValueError,"member list"):
            validate_outer(self.outer,meta,self.out,pin)
        self.out=self.root/"other"
        pin,meta=self.envelope(sum_digest="0"*64)
        with self.assertRaisesRegex(ValueError,"SHA256SUMS"):
            validate_outer(self.outer,meta,self.out,pin)

    def test_reject_unverified_prior_prerequisites(self):
        pin,meta=self.envelope(status="package exists, no native evidence")
        with self.assertRaisesRegex(ValueError,"evidence missing"):
            validate_outer(self.outer,meta,self.out,pin)

    def test_reject_inner_escape_duplicate_and_symlink(self):
        for name,attrs in (("VoidEye.app/../escape",None),
                           ("VoidEye.app/Contents/MacOS/VoidEye-Port",None),
                           ("VoidEye.app/bad",0o120777<<16)):
            with zipfile.ZipFile(self.inner,"w") as z:
                z.writestr("VoidEye.app/Contents/MacOS/voideye-port",b"fixture")
                zi=zipfile.ZipInfo(name)
                if attrs is not None: zi.external_attr=attrs
                z.writestr(zi,b"other")
            with self.assertRaises(ValueError):
                safe_inner_zip(self.inner)

    def test_only_fixture_changes_allowed(self):
        validate_diff(["port/tools/macos_wallpaper_start_smoke.py",".github/workflows/portable.yml"])
        with self.assertRaisesRegex(ValueError,"rebuild instead"):
            validate_diff(["port/app/src/settings.rs"])

if __name__ == "__main__":
    unittest.main()
