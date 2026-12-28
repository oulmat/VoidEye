"""Build a reproducible GNOME Shell install archive; this never installs or enables it."""
import argparse
import json
from pathlib import Path
import zipfile

UUID = 'voideye@oulmat.github.io'
FILES = ('extension.js', 'metadata.json', 'wire.js', 'compat.js')

def package(output):
    root = Path(__file__).resolve().parent / UUID
    assert json.loads((root / 'metadata.json').read_text(encoding='utf-8'))['uuid'] == UUID
    with zipfile.ZipFile(output, 'w') as archive:
        for name in FILES:
            entry = zipfile.ZipInfo(name, (2020, 1, 1, 0, 0, 0))
            entry.create_system = 3
            entry.external_attr = 0o100644 << 16
            entry.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(entry, (root / name).read_bytes().replace(b'\r\n', b'\n'))
    with zipfile.ZipFile(output) as archive:
        assert archive.testzip() is None and tuple(archive.namelist()) == FILES

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    package(parser.parse_args().output)
