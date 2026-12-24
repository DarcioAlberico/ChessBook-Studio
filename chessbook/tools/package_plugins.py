#!/usr/bin/env python3
"""Build the distributable plugin zips.

Sigil installs plugins from a zip whose single top-level directory is the plugin
name. This produces one per plugin under ``chessbook/dist/``.

    python chessbook/tools/package_plugins.py

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PLUGIN_DIR = ROOT / "plugins"
DIST_DIR = ROOT / "dist"

SKIP = {"__pycache__", ".pytest_cache"}


def package(name: str) -> Path:
    source = PLUGIN_DIR / name
    if not (source / "plugin.xml").is_file():
        raise SystemExit(f"{name} has no plugin.xml")

    DIST_DIR.mkdir(parents=True, exist_ok=True)
    target = DIST_DIR / f"{name}.zip"

    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
        # Sorted, and stamped with a fixed date and mode instead of the file's
        # own, so rebuilding an unchanged plugin gives an identical zip.
        for path in sorted(source.rglob("*"), key=lambda p: p.as_posix()):
            if not path.is_file() or any(part in SKIP for part in path.parts):
                continue
            info = zipfile.ZipInfo(f"{name}/{path.relative_to(source).as_posix()}")
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            archive.writestr(info, path.read_bytes())
    return target


def main() -> int:
    names = sys.argv[1:] or [
        p.name for p in sorted(PLUGIN_DIR.iterdir()) if p.is_dir()
    ]
    for name in names:
        built = package(name)
        print(f"{built.relative_to(ROOT.parent)}  ({built.stat().st_size:,} bytes)")
    print("\nInstall with Preferences > Plugins > Add Plugin.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
