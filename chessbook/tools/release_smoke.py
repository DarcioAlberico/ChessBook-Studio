#!/usr/bin/env python3
"""Verify that a staged release contains the runtime it claims to ship."""

from __future__ import annotations

import argparse
import json
import platform
from pathlib import Path

WINDOWS_REQUIRED = (
    "Sigil.exe", "python314.dll", "python3.dll", "Qt6Core.dll", "Qt6Gui.dll",
    "Qt6PrintSupport.dll", "Qt6Svg.dll", "Qt6WebEngineWidgets.dll",
    "QtWebEngineProcess.exe", "Lib/traceback.py", "python3lib/sigil_chess/_native.pyd",
)


def exists(root: Path, relative: str) -> bool:
    return (root / relative).exists()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("artifact", type=Path)
    parser.add_argument("--manifest", type=Path, default=None)
    parser.add_argument("--target", choices=("windows", "linux", "macos"),
                        default=None)
    args = parser.parse_args()
    root = args.artifact.resolve()
    target = args.target or ("windows" if platform.system() == "Windows"
                             else "macos" if platform.system() == "Darwin" else "linux")

    required = WINDOWS_REQUIRED if target == "windows" else (
        ("usr/bin/Sigil", "usr/lib/python3lib/sigil_chess/_native.abi3.so")
        if target == "linux" else ("Contents/MacOS/Sigil", "Contents/Resources/python3lib/sigil_chess/_native.abi3.so")
    )
    missing = [item for item in required if not exists(root, item)]
    manifest = args.manifest or root / "release-manifest.json"
    if not manifest.is_file():
        missing.append("release-manifest.json")
    elif not json.loads(manifest.read_text(encoding="utf-8")).get("files"):
        missing.append("release-manifest.json:files")

    if missing:
        print("SMOKE FAIL")
        for item in missing:
            print(f"  missing: {item}")
        return 1
    print(f"SMOKE PASS: {target} ({root})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
