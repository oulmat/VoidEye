"""Focused author-tool tests. Optional real two-stage DXC reproducibility: pass --dxc PATH."""
from pathlib import Path
import argparse
import json
import shutil
import tempfile
import unittest
from unittest import mock
import prepare_linux_pack as pack

EXAMPLE = Path(__file__).resolve().parents[1] / "examples" / "neon-seam"

class PackTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name)
        self.folder=self.root/"my-eye"
        shutil.copytree(EXAMPLE,self.folder)
        self.compiler=self.root/"trusted-dxc"
        self.compiler.touch()

    def test_manifest_and_source(self):
        abi,src=pack.source(self.folder)
        self.assertEqual(abi,1)
        self.assertIn(b"PSMain",src)
        (self.folder/"eye.hlsl").write_bytes(b"// imported\r\n")
        self.assertEqual(pack.source(self.folder)[1],b"// imported\n")
        for text in [b"#include \"other.hlsl\"",b"%: include \"other.hlsl\"",b"??= include \"other.hlsl\"",b"\x00foo",b"//"*140000]:
            (self.folder/"eye.hlsl").write_bytes(text)
            with self.assertRaises(ValueError):
                pack.source(self.folder)

    def test_no_traversal_or_manifest_command_execution(self):
        m=self.folder/"manifest.json"
        m.write_text(json.dumps(dict(version=1,name="Example",shader="../escape.hlsl",material_abi=2)),encoding="utf-8")
        with mock.patch.object(pack.subprocess,"run") as run:
            with self.assertRaises(ValueError):
                pack.prepare(self.folder,self.compiler)
            run.assert_not_called()

    def test_atomic_failure(self):
        before=(self.folder/"portable.vpack").read_bytes()
        with mock.patch.object(pack.subprocess,"run",side_effect=pack.subprocess.CalledProcessError(1,"DXC")):
            with self.assertRaises(pack.subprocess.CalledProcessError):
                pack.prepare(self.folder,self.compiler)
        self.assertEqual((self.folder/"portable.vpack").read_bytes(),before)

    def test_real_dxc_when_requested(self):
        if not DXC:
            self.skipTest("Pass --dxc /absolute/path/to/dxc to verify compiler output.")
        before=(self.folder/"portable.vpack").read_bytes()
        self.assertEqual(pack.prepare(self.folder,DXC).read_bytes(),before)

DXC=None
if __name__=="__main__":
    cli=argparse.ArgumentParser()
    cli.add_argument("--dxc",type=Path)
    DXC=cli.parse_args().dxc
    unittest.main(argv=["prepare-pack-tests"])
