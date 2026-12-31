"""Gathers the program and what it needs, and makes its package for this system.

    python -m pip install -r chessbook/studio/installer/requirements.txt
    python chessbook/studio/installer/package.py [--output DIR] [--work DIR] [--no-installer]

What it leaves in the output directory is a folder, which runs from any place, and
what installs it: a program on Windows, a disk image on a Mac, and a package of
Debian and an archive on Linux. The Python in it is the one that runs this. On
Windows that has to be one of python.org; on the others, one that uv installs.

It needs Rust, a C++ compiler with CMake and, on Windows, Inno Setup.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from importlib import metadata
from pathlib import Path

from systems import HERE, RESOURCES, ROOT, System, copy, present, run

STUDIO = HERE.parent

#: The plugins of this project whose work the program does not do by itself.
PLUGINS = ("TranslateBook",)

#: Of Qt, what the plugins of Sigil may use, without the web engine.
QT = {
    *("Concurrent", "Core", "Gui", "Network", "OpenGL", "OpenGLWidgets", "Pdf", "PdfWidgets"),
    *("PrintSupport", "Svg", "SvgWidgets", "UiTools", "Widgets", "Xml"),
}
#: What of it those need on Linux and on a Mac.
QT_UNDER = {"DBus", "WaylandClient", "WlShellIntegration", "XcbQpa"}
QT_PLUGINS = {
    *("iconengines", "imageformats", "platforms", "styles", "tls"),
    # Of Linux.
    *("platforminputcontexts", "platformthemes", "wayland-decoration-client"),
    *("wayland-shell-integration", "xcbglintegrations"),
}
#: Of those, the ones for machines without windows or without a keyboard.
QT_BARE = ("brcm", "eglfs", "linuxfb", "minimalegl", "virtualkeyboard", "vkkhrdisplay", "vnc")


def build_program(system: System, work: Path, folder: Path) -> None:
    target = work / "studio"
    environment = {**os.environ, "CARGO_TARGET_DIR": str(target)}
    command = ("cargo", "build", "--release", "--locked", "--package", "chessbook-studio")
    run(*command, cwd=STUDIO, env=environment)
    program = folder / system.program
    program.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(target / "release" / program.name, program)


def build_core(work: Path, home: Path) -> None:
    script = ROOT / "chessbook" / "tools" / "build_core.py"
    output = home / "python3lib" / "sigil_chess"
    run(sys.executable, script, "--target-dir", work / "core", "--output", output)


def build_libraries(system: System, work: Path, home: Path) -> None:
    cmake, made = system.find_cmake(), work / "libraries"
    run(cmake, "-S", HERE / "libraries", "-B", made, *system.cmake_options())
    run(cmake, "--build", made, "--config", "Release", "--target", "launcher_libraries")
    for name in system.libraries:
        target = home / name
        target.parent.mkdir(exist_ok=True)
        shutil.copy2(made / "bin" / target.name, target)


def is_wanted(package: str, path: str) -> bool:
    """Whether a file of a package goes along."""
    parts = path.split("/")
    if ".." in parts or "__pycache__" in parts or path.endswith((".lib", ".h", ".pxd", ".pyi")):
        return False
    if not package.startswith("PySide6") or parts[0] != "PySide6":
        return not {"tests", "include", "includes"} & set(parts)
    # Windows has at the top what the others have in "Qt".
    inside = parts[2:] if parts[1] == "Qt" else parts[1:]
    name = parts[-1]
    match inside[:-1]:
        case []:
            if name.startswith("Qt") and name.endswith((".pyd", ".so", ".dll")):
                is_library = name.endswith(".dll")
                return name.removeprefix("Qt6" if is_library else "Qt").split(".")[0] in QT
            of_python = ("pyside6.", "libpyside6.")
            of_microsoft = ("msvcp", "vcruntime", "concrt")
            return name.endswith(".py") or name.startswith(of_python + of_microsoft)
        case ["support"]:
            return name.endswith(".py")
        case ["lib", *folders]:
            library = (folders or [name])[0]
            found = re.match(r"(?:libQt6|Qt)(\w+)\.", library)
            return library.startswith("libicu") or (bool(found) and found[1] in QT | QT_UNDER)
        case ["plugins", kind]:
            return kind in QT_PLUGINS and not any(word in name for word in QT_BARE)
        case ["translations"]:
            return name.startswith("qtbase_")
    return False


def copy_packages(packages: Path) -> None:
    for line in (HERE / "requirements.txt").read_text(encoding="utf-8").splitlines():
        if not line or line.startswith("#"):
            continue
        name, wanted = line.split("==")
        try:
            package = metadata.distribution(name)
        except metadata.PackageNotFoundError:
            raise SystemExit(f"{name} is missing: install {HERE / 'requirements.txt'}") from None
        if package.version != wanted:
            raise SystemExit(f"{name} is {package.version}, and {wanted} is what goes along")
        for path in package.files or ():
            if is_wanted(name, path.as_posix()):
                target = packages / path
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path.locate(), target)


def copy_resources(home: Path) -> None:
    copy(RESOURCES / "python3lib", home / "python3lib", "_native.*")
    copy(RESOURCES / "plugin_launchers" / "python", home / "plugin_launchers" / "python")
    copy(RESOURCES / "dictionaries", home / "hunspell_dictionaries")
    for name in PLUGINS:
        copy(ROOT / "chessbook" / "plugins" / name, home / "plugins" / name)


def crates() -> list[dict]:
    """What is compiled into the program, by name."""
    told = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout
    command = ["cargo", "metadata", "--format-version", "1", "--locked"]
    command += ["--filter-platform", re.search(r"^host: (.+)$", told, re.MULTILINE)[1]]
    done = subprocess.run(command, cwd=STUDIO, capture_output=True, check=True)
    told = json.loads(done.stdout)
    packages = {package["id"]: package for package in told["packages"]}
    nodes = {node["id"]: node for node in told["resolve"]["nodes"]}
    ours = [it for it in told["workspace_members"] if packages[it]["name"] == "chessbook-studio"]
    found, waiting = set(ours), ours
    while waiting:
        for needed in nodes[waiting.pop()]["deps"]:
            is_inside = any(kind["kind"] is None for kind in needed["dep_kinds"])
            if is_inside and needed["pkg"] not in found:
                found.add(needed["pkg"])
                waiting.append(needed["pkg"])
    others = [packages[it] for it in found if packages[it]["source"]]
    return sorted(others, key=lambda package: (package["name"], package["version"]))


def copy_licenses(system: System, home: Path) -> None:
    """The ones of the Python packages are with them, in site-packages."""
    licenses = home / "licenses"
    licenses.mkdir()
    base = Path(sys.base_prefix)
    of_python = [base / "LICENSE.txt", base / "lib" / Path(system.library).name / "LICENSE.txt"]
    for source, name in (
        (ROOT / "COPYING.txt", "ChessBook Studio and Sigil.txt"),
        (ROOT / "chessbook" / "LICENSES.md", "ChessBook Studio - componentes.md"),
        (next(path for path in of_python if path.is_file()), "Python.txt"),
        (ROOT / "internal" / "gumbo" / "COPYING", "sigilgumbo.txt"),
        (ROOT / "3rdparty" / "hunspell" / "license.hunspell", "hunspell.txt"),
        (ROOT / "3rdparty" / "hunspell" / "COPYING.MPL", "hunspell - MPL.txt"),
        (ROOT / "3rdparty" / "hunspell" / "COPYING.LESSER", "hunspell - LGPL.txt"),
    ):
        shutil.copy2(source, licenses / name)
    with (licenses / "Rust.txt").open("w", encoding="utf-8") as all_of_them:
        for crate in crates():
            head = f"{crate['name']} {crate['version']} - {crate['license']}"
            print("=" * 78, head, crate["repository"] or "", "", sep="\n", file=all_of_them)
            for path in sorted(Path(crate["manifest_path"]).parent.iterdir()):
                if path.is_file() and re.match(r"(?i)(un)?licen[sc]e|copying|notice", path.name):
                    print(path.read_text(encoding="utf-8", errors="replace"), file=all_of_them)


def compile_python(system: System, home: Path) -> None:
    """The program may be where it cannot write, and must not start slowly."""
    command = [home / system.python, "-m", "compileall", "-q", "-j", "0"]
    command += ["--invalidation-mode", "unchecked-hash", "-s", home]
    folders = (system.library, "python3lib", "plugin_launchers", "plugins")
    command += [home / name for name in folders]
    run(*command, env=system.environment(home))


def check(system: System, folder: Path) -> None:
    home = system.home(folder)
    system.check(home)
    run(home / system.python, "-B", HERE / "check.py", home, env=system.environment(home))


def version() -> str:
    manifest = (STUDIO / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "(.+)"', manifest, re.MULTILINE)[1]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--output", type=Path, default=STUDIO / "dist")
    parser.add_argument("--work", type=Path, help="where the compilers keep their work")
    parser.add_argument("--no-installer", action="store_true", help="make only the folder")
    parser.add_argument("--check", type=Path, metavar="FOLDER", help="only check one that is made")
    options = parser.parse_args()
    system = present()
    if options.check:
        check(system, options.check.resolve())
        return 0
    output = options.output.resolve()
    work = (options.work or STUDIO / "target" / "package").resolve()
    folder = output / system.folder_name
    if folder.exists():
        if not (folder / system.program).is_file():
            raise SystemExit(f"{folder} is something else, and is in the way")
        shutil.rmtree(folder)
    home = system.home(folder)
    home.mkdir(parents=True)
    build_program(system, work, folder)
    system.copy_python(home)
    copy_packages(home / system.library / "site-packages")
    copy_resources(home)
    build_core(work, home)
    build_libraries(system, work, home)
    copy_licenses(system, home)
    compile_python(system, home)
    check(system, folder)
    system.finish(folder, version())
    if not options.no_installer:
        system.pack(folder, output, version())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
