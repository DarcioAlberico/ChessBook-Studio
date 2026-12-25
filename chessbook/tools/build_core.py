"""Compile the Rust chess core and put it where Python finds it.

    python chessbook/tools/build_core.py [--debug] [--target-dir DIR] [--output DIR]
                                         [--library | --with-library]

The program links the same core as a C library, which stays in the target
directory: `--library` makes that one alone, `--with-library` makes both.

The extension uses Python's stable ABI, so one build serves every Python from
3.11 on. Needs a Rust toolchain (https://rustup.rs).

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import filecmp
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WORKSPACE = ROOT / "chessbook" / "rust"
PACKAGE = ROOT / "src" / "Resource_Files" / "python3lib" / "sigil_chess"

#: What cargo names the library, and what Python wants it called.
NAMES = {
    "win32": ("_native.dll", "_native.pyd"),
    "darwin": ("lib_native.dylib", "_native.abi3.so"),
}
EXTENSION_PACKAGE = "sigil-chess-py"
LIBRARY_PACKAGE = "sigil-chess-capi"

LIBRARY, EXTENSION = NAMES.get(sys.platform, ("lib_native.so", "_native.abi3.so"))


def build(
    *,
    debug: bool = False,
    target_dir: Path | None = None,
    packages: tuple[str, ...] = (EXTENSION_PACKAGE,),
) -> Path:
    """Run cargo and return where it put the libraries."""
    target_dir = target_dir or WORKSPACE / "target"
    command = ["cargo", "build", "--locked"]
    for package in packages:
        command += ["--package", package]
    if not debug:
        command.append("--release")
    environment = {
        **os.environ,
        "PYO3_PYTHON": os.environ.get("PYO3_PYTHON", sys.executable),
        "CARGO_TARGET_DIR": str(target_dir),
    }
    if sys.platform == "darwin":
        # An extension takes the interpreter's symbols from whoever loads it.
        environment.setdefault("RUSTFLAGS", "-C link-arg=-undefined -C link-arg=dynamic_lookup")
    subprocess.run(command, cwd=WORKSPACE, env=environment, check=True)
    return target_dir / ("debug" if debug else "release")


def install(library: Path, directory: Path) -> Path:
    """Copy the library into *directory* under the name Python imports."""
    directory.mkdir(parents=True, exist_ok=True)
    destination = directory / EXTENSION
    # Left alone when it is the same: a program that is running holds it open.
    if destination.is_file() and filecmp.cmp(library, destination, shallow=False):
        return destination
    # Copied beside and moved over it, so a failed copy leaves the old one.
    fresh = destination.with_suffix(".new")
    shutil.copyfile(library, fresh)
    fresh.replace(destination)
    return destination


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--debug", action="store_true", help="build without optimisation")
    parser.add_argument("--target-dir", type=Path, help="where cargo keeps its work")
    parser.add_argument("--output", type=Path, default=PACKAGE, help="where the module goes")
    which = parser.add_mutually_exclusive_group()
    which.add_argument("--library", action="store_true", help="build only the C library")
    which.add_argument("--with-library", action="store_true", help="build the C library too")
    options = parser.parse_args()
    if shutil.which("cargo") is None:
        print("cargo was not found. Install Rust from https://rustup.rs", file=sys.stderr)
        return 1
    packages = () if options.library else (EXTENSION_PACKAGE,)
    if options.library or options.with_library:
        packages += (LIBRARY_PACKAGE,)
    try:
        directory = build(
            debug=options.debug, target_dir=options.target_dir, packages=packages
        )
    except subprocess.CalledProcessError as error:
        return error.returncode
    if not options.library:
        print(install(directory / LIBRARY, options.output))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
