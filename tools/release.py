"""Builds voidreel's release files into dist/.

    python -P tools/release.py            # builds the release exe first
    python -P tools/release.py --no-build # packages target/dist/voidreel.exe as it is

Makes:
  dist/voidreel-<version>-setup.exe        the installer (voidreel.exe plus a short footer)
  dist/voidreel-<version>-portable.zip     voidreel.exe on its own, to run without installing
  dist/SHA256SUMS.txt                      checksums for both

The setup file is the app itself: run with the footer, voidreel opens its setup window
(src/setup.rs, src/ui/setup_view.rs).
"""

import hashlib
import re
import struct
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MAGIC = b"VOIDREEL-SETUP-1"


def version() -> str:
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version\s*=\s*"([^"]+)"', text, re.M).group(1)


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def main() -> None:
    if "--no-build" not in sys.argv:
        # The `dist` profile is `release` plus link-time optimisation (see Cargo.toml).
        subprocess.run(["cargo", "build", "--profile", "dist", "--locked"], cwd=ROOT, check=True)
    exe = ROOT / "target" / "dist" / "voidreel.exe"
    app = exe.read_bytes()
    v = version()
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)

    setup = dist / f"voidreel-{v}-setup.exe"
    setup.write_bytes(app + MAGIC + struct.pack("<Q", len(app)))

    portable = dist / f"voidreel-{v}-portable.zip"
    with zipfile.ZipFile(portable, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        z.write(exe, "voidreel.exe")

    sums = dist / "SHA256SUMS.txt"
    sums.write_text(
        "".join(f"{sha256(p)}  {p.name}\n" for p in (setup, portable)), encoding="utf-8"
    )
    for p in (setup, portable, sums):
        print(f"{p.relative_to(ROOT)}  {p.stat().st_size / 1e6:.1f} MB")


if __name__ == "__main__":
    main()
