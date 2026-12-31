"""Checks that the Python beside the program has all that the plugins need.

    python3 check.py FOLDER

It is to be run by that Python, which is in the folder, and says what is wrong or
that all is well.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

import importlib
import json
import os
import sys
from pathlib import Path

HOME = Path(sys.argv[1]).resolve()

#: The libraries of the launcher, and what Qt calls the windows of the system.
GUMBO, HUNSPELL, WINDOWS = {
    "win32": ("sigilgumbo.dll", "hunspell.dll", {"windows"}),
    "darwin": ("lib/libsigilgumbo.dylib", "lib/libhunspell.dylib", {"cocoa"}),
}.get(sys.platform, ("libsigilgumbo.so", "libhunspell.so", {"xcb", "wayland"}))

STANDARD = "asyncio bz2 ctypes decimal hashlib lzma multiprocessing sqlite3 ssl tkinter xml.etree"
PACKAGES = (
    "certifi chardet chess chess.engine css_parser cssselect dulwich.porcelain html5lib "
    "lxml.etree lxml.html PIL.Image PIL.ImageTk regex six urllib3 webencodings"
)
QT = "QtCore QtGui QtNetwork QtOpenGLWidgets QtPdf QtPrintSupport QtSvg QtSvgWidgets QtUiTools"
CHESS = "sigil_chess sigil_chess.bridge sigil_chess.plugin_ui sigil_chess.core.translation_service"


def strangers():
    """The modules that were loaded from another Python."""
    files = [(name, getattr(module, "__file__", None)) for name, module in sys.modules.items()]
    # What Qt has inside a library of its own says a path that is nowhere.
    files = [(name, Path(file)) for name, file in files if file and Path(file).is_absolute()]
    own = Path(__file__).resolve()
    files = [(name, file.resolve()) for name, file in files]
    return [f"{name}: {file}" for name, file in files if HOME not in file.parents and file != own]


def launcher():
    """The parser and the dictionaries that every plugin is given."""
    sys.path.insert(0, str(HOME / "plugin_launchers" / "python"))
    # The launcher asks for it with these letters.
    os.environ["SigilGumboLibPath"] = str(HOME / GUMBO)  # noqa: SIM112
    from sigil_gumbo_bs4_adapter import parse

    page = str(parse("<p>&eacute;<br/><svg viewbox='0'/></p>"))
    assert "<body><p>\u00e9<br" in page and 'viewBox="0"' in page, page

    from pluginhunspell import HunspellChecker

    spelling = HunspellChecker(str(HOME / HUNSPELL))
    words = HOME / "hunspell_dictionaries" / "en_US"
    spelling.loadDictionary(f"{words}.aff", f"{words}.dic")
    assert spelling.check("bishop") and not spelling.check("bishpo"), "the dictionary is wrong"


def windows():
    from PIL import Image
    from PySide6 import QtGui, QtWidgets

    application = QtWidgets.QApplication([])
    assert application.platformName() in WINDOWS, application.platformName()
    formats = {bytes(it).decode() for it in QtGui.QImageReader.supportedImageFormats()}
    assert {"svg", "jpeg", "png", "webp"} <= formats, formats
    QtWidgets.QMessageBox().winId()
    Image.new("RGB", (2, 2)).tobytes()
    import tkinter

    tkinter.Tcl().eval("clock seconds")


def chess():
    from sigil_chess._core import call

    assert callable(call)
    from sigil_chess.core import san

    assert san.PIECE_LETTERS


def main():
    wrong = []

    def attempt(name, what):
        try:
            what()
        except Exception as error:
            wrong.append(f"{name}: {type(error).__name__}: {error}")

    names = [*STANDARD.split(), *PACKAGES.split(), *(f"PySide6.{it}" for it in QT.split())]
    for name in [*names, *CHESS.split()]:
        attempt(name, lambda name=name: importlib.import_module(name))
    for what in (launcher, windows, chess):
        attempt(what.__name__, what)
    wrong += strangers()
    print(json.dumps({"python": sys.version.split()[0], "wrong": wrong}, indent=1))
    return 1 if wrong else 0


if __name__ == "__main__":
    raise SystemExit(main())
