"""Gathers the program and what it needs, and makes its installer for Windows.

    python -m pip install -r chessbook/studio/installer/requirements.txt
    python chessbook/studio/installer/package.py [--output DIR] [--work DIR] [--no-installer]

What it leaves in the output directory is the folder "ChessBook Studio", which
runs from any place, and the installer that has it inside. The Python in it is
the one that runs this, which has to be one of python.org.

It needs Rust, the C++ compiler of Visual Studio with its CMake, and Inno Setup.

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
import sysconfig
from importlib import metadata
from pathlib import Path

HERE = Path(__file__).resolve().parent
STUDIO = HERE.parent
ROOT = STUDIO.parents[1]
RESOURCES = ROOT / "src" / "Resource_Files"

NAME = "ChessBook Studio"
PROGRAM = "chessbook-studio.exe"
#: The plugins of this project whose work the program does not do by itself.
PLUGINS = ("TranslateBook",)

#: Of the standard library, what only serves who writes Python.
UNUSED = {"ensurepip", "idlelib", "site-packages", "test", "tests", "turtledemo", "venv"}

#: Of Qt, what the plugins of Sigil may use, without the web engine.
QT = {
    *("Concurrent", "Core", "Gui", "Network", "OpenGL", "OpenGLWidgets", "Pdf", "PdfWidgets"),
    *("PrintSupport", "Svg", "SvgWidgets", "UiTools", "Widgets", "Xml"),
}
QT_PLUGINS = ("iconengines", "imageformats", "platforms", "styles", "tls")


def run(*command: object, **options: object) -> None:
    print("+", *command, flush=True)
    done = subprocess.run([str(part) for part in command], **options)
    if done.returncode:
        raise SystemExit(f"{Path(str(command[0])).name} ended with {done.returncode}")


def find_cmake() -> str:
    if found := shutil.which("cmake"):
        return found
    programs = Path(os.environ["PROGRAMFILES(X86)"])
    vswhere = programs / "Microsoft Visual Studio" / "Installer" / "vswhere.exe"
    if vswhere.is_file():
        command = [vswhere, "-latest", "-products", "*", "-find", r"**\CMake\bin\cmake.exe"]
        found = subprocess.run(command, capture_output=True, text=True, check=True).stdout
        if found.strip():
            return found.splitlines()[0]
    raise SystemExit("CMake was not found. It comes with the C++ tools of Visual Studio.")


def find_inno() -> str:
    if found := shutil.which("iscc"):
        return found
    places = [os.environ.get(name) for name in ("ProgramFiles(x86)", "ProgramFiles")]
    places.append(os.path.join(os.environ["LOCALAPPDATA"], "Programs"))
    for place in filter(None, places):
        for found in sorted(Path(place).glob("Inno Setup */ISCC.exe"), reverse=True):
            return str(found)
    raise SystemExit("Inno Setup was not found. It is at https://jrsoftware.org/isdl.php")


def copy(source: Path, target: Path, *unwanted: str) -> None:
    """A folder, without what Python leaves in it."""
    ignored = shutil.ignore_patterns("__pycache__", *unwanted)
    shutil.copytree(source, target, ignore=ignored, dirs_exist_ok=True)


def build_program(work: Path, folder: Path) -> None:
    target = work / "studio"
    environment = {**os.environ, "CARGO_TARGET_DIR": str(target)}
    command = ("cargo", "build", "--release", "--locked", "--package", "chessbook-studio")
    run(*command, cwd=STUDIO, env=environment)
    shutil.copy2(target / "release" / PROGRAM, folder)


def build_core(work: Path, folder: Path) -> None:
    script = ROOT / "chessbook" / "tools" / "build_core.py"
    output = folder / "python3lib" / "sigil_chess"
    run(sys.executable, script, "--target-dir", work / "core", "--output", output)


def build_libraries(work: Path, folder: Path) -> None:
    cmake, made = find_cmake(), work / "libraries"
    run(cmake, "-S", HERE / "libraries", "-B", made, "-A", "x64")
    run(cmake, "--build", made, "--config", "Release", "--target", "launcher_libraries")
    for name in ("sigilgumbo.dll", "hunspell.dll"):
        shutil.copy2(made / "bin" / "Release" / name, folder)


def copy_python(folder: Path) -> None:
    base = Path(sys.base_prefix)
    library = f"python{sys.version_info.major}{sys.version_info.minor}.dll"
    if not (base / library).is_file() or sysconfig.get_platform() != "win-amd64":
        raise SystemExit(f"This Python is not a 64-bit one of python.org: {base}")
    shutil.copy2(base / "python.exe", folder / "python3.exe")
    for name in (library, "python3.dll", "vcruntime140.dll", "vcruntime140_1.dll"):
        shutil.copy2(base / name, folder)
    copy(base / "Lib", folder / "Lib", *UNUSED)
    (folder / "DLLs").mkdir()
    for path in (base / "DLLs").iterdir():
        is_of_tests = path.name.startswith(("_test", "_ctypes_test"))
        if path.suffix in (".pyd", ".dll") and not is_of_tests:
            shutil.copy2(path, folder / "DLLs")
    for name in ("tcl8", "tcl8.6", "tk8.6"):
        copy(base / "tcl" / name, folder / "tcl" / name, "demos", "tzdata")


def is_wanted(package: str, path: str) -> bool:
    """Whether a file of a package goes along."""
    parts = path.split("/")
    if ".." in parts or "__pycache__" in parts or path.endswith((".lib", ".h", ".pxd", ".pyi")):
        return False
    if not package.startswith("PySide6") or parts[0] != "PySide6":
        return not {"tests", "include", "includes"} & set(parts)
    name = parts[-1]
    match parts[1:-1]:
        case []:
            is_binding = name.startswith("Qt") and name.endswith(".pyd")
            is_library = name.startswith("Qt6") and name.endswith(".dll")
            if is_binding or is_library:
                return name.removeprefix("Qt6" if is_library else "Qt").split(".")[0] in QT
            is_runtime = name.startswith(("pyside6.", "msvcp", "vcruntime", "concrt"))
            return name.endswith(".py") or is_runtime
        case ["support"]:
            return name.endswith(".py")
        case ["plugins", kind]:
            return kind in QT_PLUGINS
        case ["translations"]:
            return name.startswith("qtbase_")
    return False


def copy_packages(folder: Path) -> None:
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
                target = folder / "Lib" / "site-packages" / path
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path.locate(), target)


def copy_resources(folder: Path) -> None:
    copy(RESOURCES / "python3lib", folder / "python3lib", "_native.*")
    copy(RESOURCES / "plugin_launchers" / "python", folder / "plugin_launchers" / "python")
    copy(RESOURCES / "dictionaries", folder / "hunspell_dictionaries")
    for name in PLUGINS:
        copy(ROOT / "chessbook" / "plugins" / name, folder / "plugins" / name)


def crates() -> list[dict]:
    """What is compiled into the program, by name."""
    command = ["cargo", "metadata", "--format-version", "1", "--locked"]
    command += ["--filter-platform", "x86_64-pc-windows-msvc"]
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


def copy_licenses(folder: Path) -> None:
    """The ones of the Python packages are with them, in site-packages."""
    licenses = folder / "licenses"
    licenses.mkdir()
    for source, name in (
        (ROOT / "COPYING.txt", "ChessBook Studio and Sigil.txt"),
        (ROOT / "chessbook" / "LICENSES.md", "ChessBook Studio - componentes.md"),
        (Path(sys.base_prefix) / "LICENSE.txt", "Python.txt"),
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


def environment_of(folder: Path) -> dict[str, str]:
    """What the program gives its Python, on a machine that has no other."""
    kept = ("SystemRoot", "SystemDrive", "TEMP", "TMP", "APPDATA", "LOCALAPPDATA", "USERPROFILE")
    qt = folder / "Lib" / "site-packages" / "PySide6" / "plugins"
    return {name: os.environ[name] for name in kept if name in os.environ} | {
        "PATH": f"{folder};{os.environ['SYSTEMROOT']}\\System32",
        "PYTHONHOME": str(folder),
        "PYTHONPATH": str(folder / "python3lib"),
        "PYTHONNOUSERSITE": "1",
        "PYTHONIOENCODING": "UTF-8",
        "QT_PLUGIN_PATH": str(qt),
    }


def compile_python(folder: Path) -> None:
    """The program may be where it cannot write, and must not start slowly."""
    command = [folder / "python3.exe", "-m", "compileall", "-q", "-j", "0"]
    command += ["--invalidation-mode", "unchecked-hash", "-s", folder]
    command += [folder / name for name in ("Lib", "python3lib", "plugin_launchers", "plugins")]
    run(*command, env=environment_of(folder))


def check(folder: Path) -> None:
    run(folder / "python3.exe", "-B", HERE / "check.py", env=environment_of(folder))


def version() -> str:
    manifest = (STUDIO / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'^version = "(.+)"', manifest, re.MULTILINE)[1]


def make_installer(folder: Path, output: Path) -> None:
    run(
        find_inno(),
        "/Qp",
        f"/DVersion={version()}",
        f"/DFolder={folder}",
        f"/DRoot={ROOT}",
        f"/O{output}",
        HERE / "ChessBookStudio.iss",
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--output", type=Path, default=STUDIO / "dist")
    parser.add_argument("--work", type=Path, help="where the compilers keep their work")
    parser.add_argument("--no-installer", action="store_true", help="make only the folder")
    parser.add_argument("--check", type=Path, metavar="FOLDER", help="only check one that is made")
    options = parser.parse_args()
    if options.check:
        check(options.check.resolve())
        return 0
    output = options.output.resolve()
    work = (options.work or STUDIO / "target" / "package").resolve()
    folder = output / NAME
    if folder.exists():
        if not (folder / PROGRAM).is_file():
            raise SystemExit(f"{folder} is something else, and is in the way")
        shutil.rmtree(folder)
    folder.mkdir(parents=True)
    build_program(work, folder)
    copy_python(folder)
    copy_packages(folder)
    copy_resources(folder)
    build_core(work, folder)
    build_libraries(work, folder)
    copy_licenses(folder)
    compile_python(folder)
    check(folder)
    if not options.no_installer:
        make_installer(folder, output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
