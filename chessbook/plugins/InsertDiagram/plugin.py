#!/usr/bin/env python3

"""InsertDiagram - put chess diagrams into an EPUB.

Two ways to work, because authors work both ways:

Placeholders
    Write ``[[FEN: r1bqkb1r/pppp1ppp/2n2n2/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R]]``
    anywhere in your text and run this plugin. Every placeholder in every
    selected file becomes a diagram. Nothing interrupts the writing.

One at a time
    With no placeholders found, the dialog takes a single FEN and appends the
    diagram to the selected file.

Diagrams are cached by position and options, so the same position used in three
chapters ships as one file.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

import sys

# The chess core ships inside the application's python3lib, which is already on
# sys.path when a plugin runs. Failing here means a broken installation, and
# saying so plainly beats an ImportError traceback in a dialog.
try:
    from sigil_chess.layout.chapters import append_diagram, fill_placeholders
    from sigil_chess.render.svg import RenderOptions
except ImportError as exc:  # pragma: no cover - installation problem
    print(f"ChessBook core not found: {exc}")
    print("This plugin needs ChessBook Studio, not stock Sigil.")
    raise

PREFS_DEFAULTS = {
    "size_mm": 45.0,
    "orientation": "white",
    "coordinates": False,
    "border": "thin",
    "side_to_move": "marker",
}


def run(bk):
    prefs = bk.getPrefs()
    for key, value in PREFS_DEFAULTS.items():
        prefs.setdefault(key, value)

    targets = _target_files(bk)
    if not targets:
        print("No text files to work on.")
        return 1

    options = _render_options(prefs)
    filled = [(ident, fill_placeholders(bk.readfile(ident), options)) for ident in targets]
    filled = [(ident, chapter) for ident, chapter in filled if chapter]

    if filled:
        placed, added = _write(bk, filled)
        print(f"Replaced {placed} placeholder(s) with {added} diagram file(s).")
    else:
        fen = _ask_for_fen(bk)
        if not fen:
            print("Cancelled.")
            return 0
        target = targets[0]
        try:
            chapter = append_diagram(bk.readfile(target), fen, options)
        except ValueError as exc:
            print(f"That FEN could not be read: {exc}")
            return 1
        _, added = _write(bk, [(target, chapter)])
        print(f"Inserted 1 diagram ({added} new file(s)).")

    bk.savePrefs(prefs)
    return 0


# --------------------------------------------------------------------------
# The book
# --------------------------------------------------------------------------


def _target_files(bk):
    """The files to act on: what is selected, or the whole book."""
    selected = [
        ident
        for ident, _href in bk.selected_iter()
        if bk.id_to_mime(ident) == "application/xhtml+xml"
    ]
    if selected:
        return selected
    return [ident for ident, _href in bk.text_iter()]


def _write(bk, filled):
    """Put the chapters and their drawings in the book; count both."""
    placed = 0
    added = set()
    for ident, chapter in filled:
        for name, svg in chapter.drawings.items():
            if name not in added and bk.basename_to_id(name) is None:
                bk.addfile(name.removesuffix(".svg"), name, svg, "image/svg+xml")
                added.add(name)
        if chapter.placed:
            bk.writefile(ident, chapter.text)
            placed += chapter.placed
        for bad in chapter.unreadable:
            print(f"  Skipped unreadable FEN: {bad}")
    return placed, len(added)


# --------------------------------------------------------------------------
# Interface
# --------------------------------------------------------------------------


def _render_options(prefs):
    return RenderOptions(
        size_mm=float(prefs.get("size_mm", 45.0)),
        orientation=prefs.get("orientation", "white"),
        coordinates=bool(prefs.get("coordinates", False)),
        border=prefs.get("border", "thin"),
        side_to_move=prefs.get("side_to_move", "marker"),
    )


def _ask_for_fen(bk):
    """Ask for a single FEN. Falls back to stdin where Qt is unavailable."""
    try:
        from plugin_utils import QtWidgets
    except ImportError:  # pragma: no cover - headless or old Sigil
        return input("FEN: ").strip()

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication(sys.argv)
    text, accepted = QtWidgets.QInputDialog.getText(
        None,
        "Insert Diagram",
        "No [[FEN: ...]] placeholders were found.\n"
        "Paste a position to append a diagram to this file:",
    )
    del app
    return text.strip() if accepted else ""


def main():
    print("This script is meant to be run as a Sigil plugin.")
    return -1


if __name__ == "__main__":
    sys.exit(main())
