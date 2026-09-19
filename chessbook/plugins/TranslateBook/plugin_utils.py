#!/usr/bin/env python
# -*- coding: utf-8 -*-

"""Small Qt compatibility bridge supplied to Sigil plugins.

Besides picking the binding that matches Sigil's Qt major version, this keeps
the plugin process on ONE Qt runtime.  Sigil starts the plugin with
``QT_PLUGIN_PATH`` and ``QT_QPA_PLATFORM_PLUGIN_PATH`` pointing at its own
program directory, so the Qt that PySide6 brings along would load Sigil's
style, icon and image plugins -- built against a different Qt build.  Mixing
the two corrupts memory and the process dies with an access violation, most
often inside a complex widget such as the file dialog.  The environment is
cleaned and the library path pinned here, before any QApplication exists.
"""

import os

_runtime = os.environ.get("SIGIL_QT_RUNTIME_VERSION", "6.0.0")
_major = int(_runtime.split(".", 1)[0])

if _major == 6:
    from PySide6 import QtWidgets  # noqa: F401
elif _major == 5:
    from PyQt5 import QtWidgets  # noqa: F401
else:  # pragma: no cover - unsupported Sigil runtime
    raise ImportError(f"Unsupported Sigil Qt runtime: {_runtime}")


def _own_plugin_dir():
    """The plugin directory of the Qt build the binding itself ships."""
    root = os.path.dirname(os.path.abspath(QtWidgets.__file__))
    for candidate in ("plugins", os.path.join("Qt6", "plugins"), os.path.join("Qt5", "plugins")):
        path = os.path.join(root, candidate)
        if os.path.isdir(path):
            return path
    return None


def _pin_qt_runtime():
    for variable in ("QT_PLUGIN_PATH", "QT_QPA_PLATFORM_PLUGIN_PATH"):
        os.environ.pop(variable, None)
    plugin_dir = _own_plugin_dir()
    if plugin_dir is not None:
        QtWidgets.QApplication.setLibraryPaths([plugin_dir])
        platforms = os.path.join(plugin_dir, "platforms")
        if os.path.isdir(platforms):
            os.environ["QT_QPA_PLATFORM_PLUGIN_PATH"] = platforms


_pin_qt_runtime()
