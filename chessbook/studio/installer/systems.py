"""What is different in the package of each system.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import os
import platform
import plistlib
import shutil
import subprocess
import sys
import sysconfig
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RESOURCES = ROOT / "src" / "Resource_Files"
ICONS = RESOURCES / "icon" / "app_icons_alt"

NAME = "ChessBook Studio"
SITE = "https://github.com/DarcioAlberico/ChessBook-Studio"

#: Of the standard library, what only serves who writes Python.
UNUSED = {"ensurepip", "idlelib", "site-packages", "test", "tests", "turtledemo", "venv"}


def run(*command: object, **options: object) -> None:
    print("+", *command, flush=True)
    done = subprocess.run([str(part) for part in command], **options)
    if done.returncode:
        raise SystemExit(f"{Path(str(command[0])).name} ended with {done.returncode}")


def copy(source: Path, target: Path, *unwanted: str) -> None:
    """A folder, without what Python leaves in it."""
    ignored = shutil.ignore_patterns("__pycache__", *unwanted)
    shutil.copytree(source, target, ignore=ignored, dirs_exist_ok=True)


class System:
    #: The folder that is made, and the program in it.
    folder_name = "chessbook-studio"
    program = "chessbook-studio"
    #: The Python of the package and its library.
    python = "python/bin/python3"
    library = f"python/lib/python{sys.version_info.major}.{sys.version_info.minor}"
    #: The libraries of the launcher of the plugins.
    libraries = ("libsigilgumbo.so", "libhunspell.so")

    def home(self, folder: Path) -> Path:
        """Where all but the program is, in the folder that is made."""
        return folder

    def find_cmake(self) -> str:
        if found := shutil.which("cmake"):
            return found
        raise SystemExit("CMake was not found.")

    def cmake_options(self) -> list[str]:
        return ["-DCMAKE_BUILD_TYPE=Release"]

    def copy_python(self, home: Path) -> None:
        """The one of python-build-standalone, which runs from any place."""
        if sysconfig.get_config_var("PYTHON_BUILD_STANDALONE") != 1:
            raise SystemExit(f"This Python is not one that uv installs: {sys.base_prefix}")
        base = Path(sys.base_prefix)
        program = home / self.python
        program.parent.mkdir(parents=True)
        shutil.copy2((base / "bin" / "python3").resolve(), program)
        library = home / self.library
        copy(base / "lib" / library.name, library, *UNUSED, "config-*")
        # The one of the program itself is only there when it is not inside it.
        wanted = ["tcl*", "tk*", "libtcl*", "libtk*"]
        if b"libpython3." in program.read_bytes():
            wanted.append("libpython3.*")
        for pattern in wanted:
            for path in (base / "lib").glob(pattern):
                target = library.parent / path.name
                if path.is_dir():
                    copy(path, target, "demos", "tzdata")
                elif not path.is_symlink():
                    shutil.copy2(path, target)

    def environment(self, home: Path) -> dict[str, str]:
        """What the program gives its Python, on a machine that has no other."""
        kept = ("HOME", "TMPDIR", "LANG", "DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR")
        return {name: os.environ[name] for name in kept if name in os.environ} | {
            "PATH": "/usr/bin:/bin",
            "PYTHONPATH": str(home / "python3lib"),
            "PYTHONNOUSERSITE": "1",
            "PYTHONIOENCODING": "UTF-8",
        }

    def check(self, home: Path) -> None:
        """What only this system can say of it."""

    def finish(self, folder: Path, version: str) -> None:
        """What is to be done when all is there."""

    def pack(self, folder: Path, output: Path, version: str) -> None:
        raise NotImplementedError


class Windows(System):
    folder_name = NAME
    program = "chessbook-studio.exe"
    python = "python3.exe"
    library = "Lib"
    libraries = ("sigilgumbo.dll", "hunspell.dll")

    def find_cmake(self) -> str:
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

    def cmake_options(self) -> list[str]:
        return ["-A", "x64"]

    def copy_python(self, home: Path) -> None:
        """The one of python.org."""
        base = Path(sys.base_prefix)
        library = f"python{sys.version_info.major}{sys.version_info.minor}.dll"
        if not (base / library).is_file() or sysconfig.get_platform() != "win-amd64":
            raise SystemExit(f"This Python is not a 64-bit one of python.org: {base}")
        shutil.copy2(base / "python.exe", home / self.python)
        for name in (library, "python3.dll", "vcruntime140.dll", "vcruntime140_1.dll"):
            shutil.copy2(base / name, home)
        copy(base / "Lib", home / self.library, *UNUSED)
        (home / "DLLs").mkdir()
        for path in (base / "DLLs").iterdir():
            is_of_tests = path.name.startswith(("_test", "_ctypes_test"))
            if path.suffix in (".pyd", ".dll") and not is_of_tests:
                shutil.copy2(path, home / "DLLs")
        # Which there are changes with the version. Beside them are the libraries.
        for pattern in ("tcl[0-9]*", "tk[0-9]*"):
            for path in filter(Path.is_dir, (base / "tcl").glob(pattern)):
                copy(path, home / "tcl" / path.name, "demos", "tzdata")

    def environment(self, home: Path) -> dict[str, str]:
        kept = ("SystemRoot", "SystemDrive", "TEMP", "TMP")
        kept += ("APPDATA", "LOCALAPPDATA", "USERPROFILE")
        return {name: os.environ[name] for name in kept if name in os.environ} | {
            "PATH": f"{home};{os.environ['SYSTEMROOT']}\\System32",
            "PYTHONHOME": str(home),
            "PYTHONPATH": str(home / "python3lib"),
            "PYTHONNOUSERSITE": "1",
            "PYTHONIOENCODING": "UTF-8",
            "QT_PLUGIN_PATH": str(home / "Lib" / "site-packages" / "PySide6" / "plugins"),
        }

    def find_inno(self) -> str:
        if found := shutil.which("iscc"):
            return found
        places = [os.environ.get(name) for name in ("ProgramFiles(x86)", "ProgramFiles")]
        places.append(os.path.join(os.environ["LOCALAPPDATA"], "Programs"))
        for place in filter(None, places):
            for found in sorted(Path(place).glob("Inno Setup */ISCC.exe"), reverse=True):
                return str(found)
        raise SystemExit("Inno Setup was not found. It is at https://jrsoftware.org/isdl.php")

    def pack(self, folder: Path, output: Path, version: str) -> None:
        defined = {"Version": version, "Folder": folder, "Root": ROOT}
        options = [f"/D{name}={value}" for name, value in defined.items()]
        script = HERE / "ChessBookStudio.iss"
        run(self.find_inno(), "/Qp", *options, f"/O{output}", script)


#: What Debian and Ubuntu call what the program and its Qt load.
NEEDED = """
libc6 (>= {libc}), libstdc++6, libwebkit2gtk-4.1-0, libgtk-3-0, libegl1, libgl1, libdbus-1-3,
libfontconfig1, libx11-xcb1, libxcb-cursor0, libxcb-icccm4, libxcb-image0, libxcb-keysyms1,
libxcb-randr0, libxcb-render-util0, libxcb-shape0, libxcb-xinerama0, libxcb-xkb1,
libxkbcommon-x11-0, xdg-utils
"""

CONTROL = """\
Package: chessbook-studio
Version: {version}
Section: editors
Priority: optional
Architecture: {machine}
Maintainer: ChessBook Studio contributors
Installed-Size: {size}
Depends: {needed}
Recommends: mesa-vulkan-drivers, xdg-desktop-portal
Homepage: {site}
Description: Editor of e-books of chess
 It edits EPUB books, makes them from games in PGN, and draws, reads and
 analyses the diagrams in them.
"""

ENTRY = """\
[Desktop Entry]
Type=Application
Name=ChessBook Studio
Comment=Editor of e-books of chess
Comment[pt_BR]=Editor de livros de xadrez
Exec=chessbook-studio %f
Icon=chessbook-studio
Categories=Office;Publishing;
MimeType=application/epub+zip;application/vnd.chess-pgn;
StartupWMClass=chessbook-studio
"""


class Linux(System):
    def check(self, home: Path) -> None:
        """Qt does not say which library it did not find."""
        missing = {}
        libraries = list(home.rglob("*.so*"))
        # Some are only found by the one that has them loaded before.
        present = {path.name for path in libraries}
        for path in [home / self.program, home / self.python, *libraries]:
            if path.is_file() and not path.is_symlink():
                told = subprocess.run(["ldd", path], capture_output=True, text=True).stdout
                for line in told.splitlines():
                    name = line.split()[0]
                    if "not found" in line and name not in present:
                        missing.setdefault(name, path.name)
        if missing:
            told = ", ".join(f"{name} (of {user})" for name, user in missing.items())
            raise SystemExit(f"This system lacks {told}")

    def pack(self, folder: Path, output: Path, version: str) -> None:
        machine = platform.machine()
        name = f"ChessBookStudio-{version}-Linux-{machine}"
        run("tar", "-C", output, "-cJf", output / f"{name}.tar.xz", folder.name)
        self.pack_debian(folder, output / f"{name}.deb", version, machine)

    def pack_debian(self, folder: Path, package: Path, version: str, machine: str) -> None:
        tree = package.with_suffix("")
        shutil.rmtree(tree, ignore_errors=True)
        usr = tree / "usr"
        shutil.copytree(folder, usr / "lib" / folder.name, symlinks=True)
        (usr / "bin").mkdir()
        (usr / "bin" / self.program).symlink_to(f"../lib/{folder.name}/{self.program}")
        entries = usr / "share" / "applications"
        entries.mkdir(parents=True)
        (entries / "chessbook-studio.desktop").write_text(ENTRY, encoding="utf-8")
        for size in (16, 32, 48, 64, 128, 256, 512):
            icons = usr / "share" / "icons" / "hicolor" / f"{size}x{size}" / "apps"
            icons.mkdir(parents=True)
            shutil.copyfile(ICONS / f"app_icon_{size}.png", icons / "chessbook-studio.png")
        papers = usr / "share" / "doc" / "chessbook-studio"
        papers.mkdir(parents=True)
        shutil.copyfile(ROOT / "chessbook" / "LICENSES.md", papers / "copyright")
        size = sum(path.lstat().st_size for path in tree.rglob("*")) // 1024
        libc = platform.libc_ver()[1]
        control = CONTROL.format(
            version=version,
            machine={"x86_64": "amd64", "aarch64": "arm64"}[machine],
            size=size,
            needed=" ".join(NEEDED.format(libc=libc).split()),
            site=SITE,
        )
        (tree / "DEBIAN").mkdir()
        (tree / "DEBIAN" / "control").write_text(control, encoding="utf-8")
        run("chmod", "-R", "u+rwX,go+rX,go-w", tree)
        run("dpkg-deb", "--root-owner-group", "-Zxz", "--build", tree, package)
        shutil.rmtree(tree)


class Mac(System):
    folder_name = f"{NAME}.app"
    program = "Contents/MacOS/chessbook-studio"
    libraries = ("lib/libsigilgumbo.dylib", "lib/libhunspell.dylib")
    #: What the Qt of the plugins asks for.
    oldest = "13.0"

    def home(self, folder: Path) -> Path:
        return folder / "Contents"

    def finish(self, folder: Path, version: str) -> None:
        home = self.home(folder)
        self.thin(home / self.library / "site-packages")
        resources = home / "Resources"
        resources.mkdir(exist_ok=True)
        shutil.copyfile(ICONS / "Sigil.icns", resources / "app.icns")
        kinds = {"EPUB": "epub", "PGN": "pgn"}
        about = {
            "CFBundleIdentifier": "io.github.darcioalberico.chessbook-studio",
            "CFBundleName": NAME,
            "CFBundleDisplayName": NAME,
            "CFBundleExecutable": Path(self.program).name,
            "CFBundleIconFile": "app.icns",
            "CFBundlePackageType": "APPL",
            "CFBundleInfoDictionaryVersion": "6.0",
            "CFBundleShortVersionString": version,
            "CFBundleVersion": version,
            "CFBundleDevelopmentRegion": "en",
            # The dialogs of the system come in the language of the user.
            "CFBundleAllowMixedLocalizations": True,
            "LSMinimumSystemVersion": self.oldest,
            "LSApplicationCategoryType": "public.app-category.productivity",
            "NSHighResolutionCapable": True,
            # It can open them, and is not the one that does unless it is chosen.
            "CFBundleDocumentTypes": [
                {
                    "CFBundleTypeName": name,
                    "CFBundleTypeExtensions": [extension],
                    "CFBundleTypeRole": "Editor",
                    "LSHandlerRank": "Alternate",
                }
                for name, extension in kinds.items()
            ],
        }
        (home / "Info.plist").write_bytes(plistlib.dumps(about))
        # Nobody vouches for it, but a Mac runs nothing that is not signed at all.
        run("codesign", "--force", "--sign", "-", folder)
        run("codesign", "--verify", "--strict", "--verbose", folder)

    def thin(self, packages: Path) -> None:
        """Takes out of them what is of the other processor, half of each."""
        machine = platform.machine()
        for path in packages.rglob("*"):
            if path.is_symlink() or not path.is_file():
                continue
            with path.open("rb") as file:
                if file.read(4) != b"\xca\xfe\xba\xbe":
                    continue
            told = subprocess.run(["lipo", "-archs", path], capture_output=True, text=True)
            if machine in told.stdout.split() and len(told.stdout.split()) > 1:
                run("lipo", path, "-thin", machine, "-output", path)

    def pack(self, folder: Path, output: Path, version: str) -> None:
        stage = output / "stage"
        shutil.rmtree(stage, ignore_errors=True)
        stage.mkdir()
        # "ditto" keeps what the signature is made of.
        run("ditto", folder, stage / folder.name)
        (stage / "Applications").symlink_to("/Applications")
        kind = {"arm64": "Apple", "x86_64": "Intel"}[platform.machine()]
        image = output / f"ChessBookStudio-{version}-macOS-{kind}.dmg"
        options = ("-volname", NAME, "-format", "UDZO", "-ov")
        run("hdiutil", "create", *options, "-srcfolder", stage, image)
        shutil.rmtree(stage)


def present() -> System:
    return {"win32": Windows, "darwin": Mac}.get(sys.platform, Linux)()
