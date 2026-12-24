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

import re
import sys

# The chess core ships inside the application's python3lib, which is already on
# sys.path when a plugin runs. Failing here means a broken installation, and
# saying so plainly beats an ImportError traceback in a dialog.
try:
    from sigil_chess.core.fen import parse_fen
    from sigil_chess.render.svg import RenderOptions, render_svg
    from sigil_chess.render.xmltext import xml_escape
except ImportError as exc:  # pragma: no cover - installation problem
    print(f"ChessBook core not found: {exc}")
    print("This plugin needs ChessBook Studio, not stock Sigil.")
    raise

PLACEHOLDER_RE = re.compile(r"\[\[\s*FEN\s*:\s*([^\]]+?)\s*\]\]", re.IGNORECASE)

#: Elements that hold text only, so a figure cannot be written inside one.
TEXT_BLOCK_RE = re.compile(
    r"<(p|h[1-6])\b([^>]*)(?<!/)>(.*?)</\1\s*>", re.IGNORECASE | re.DOTALL
)
_TAG_RE = re.compile(r"<(/?)([\w:-]+)[^>]*?(/?)>")
_ID_RE = re.compile(r"""\s+id\s*=\s*("[^"]*"|'[^']*')""")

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

    found = _scan(bk, targets)
    options = _render_options(prefs)

    if found:
        placed, added = _replace_placeholders(bk, found, options)
        print(f"Replaced {placed} placeholder(s) with {added} diagram file(s).")
    else:
        fen = _ask_for_fen(bk)
        if not fen:
            print("Cancelled.")
            return 0
        placed, added = _append_single(bk, targets[0], fen, options)
        if not placed:
            return 1
        print(f"Inserted 1 diagram ({added} new file(s)).")

    bk.savePrefs(prefs)
    return 0


# --------------------------------------------------------------------------
# Finding work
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


def _scan(bk, targets):
    """Return [(file id, [fen, ...])] for every file holding a placeholder."""
    found = []
    for ident in targets:
        text = bk.readfile(ident)
        matches = PLACEHOLDER_RE.findall(text)
        if matches:
            found.append((ident, matches))
    return found


# --------------------------------------------------------------------------
# Doing the work
# --------------------------------------------------------------------------


def _replace_placeholders(bk, found, options):
    placed = 0
    added = 0
    cache = {}

    for ident, _ in found:
        text = bk.readfile(ident)
        errors = []

        def substitute(match, ident=ident, errors=errors):
            nonlocal placed, added
            raw = match.group(1)
            report = parse_fen(raw)
            if report.normalized is None:
                errors.append(raw)
                return match.group(0)  # leave it alone so the author can see it

            figure, was_new = _diagram_figure(bk, report.normalized, options, cache)
            placed += 1
            added += 1 if was_new else 0
            return figure

        new_text = PLACEHOLDER_RE.sub(
            substitute, _lift_placeholders(text)
        ) if PLACEHOLDER_RE.search(text) else text
        if new_text != text:
            bk.writefile(ident, new_text)
        for bad in errors:
            print(f"  Skipped unreadable FEN: {bad}")

    return placed, added


def _lift_placeholders(text):
    """Move every usable placeholder out of the paragraph or heading around it.

    The paragraph is split where that leaves both halves well-formed; where the
    placeholder sits inside inline markup, it goes after the paragraph instead.
    """

    def lift(match):
        tag, attrs, inner = match.groups()
        usable = [
            found for found in PLACEHOLDER_RE.finditer(inner)
            if parse_fen(found.group(1)).normalized is not None
        ]
        if not usable:
            return match.group(0)

        # *held* is the text since the last place the block could be split,
        # *deferred* the figures whose placeholders sit inside that text.
        out, deferred, held, done, opened = [], [], "", 0, False

        def close(part):
            nonlocal opened
            if part.strip():
                use = _ID_RE.sub("", attrs) if opened else attrs
                out.append(f"<{tag}{use}>{part}</{tag}>")
                opened = True

        for found in usable:
            held += inner[done:found.start()]
            done = found.end()
            if not _balanced(held):
                deferred.append(found.group(0))
                continue
            close(held)
            out.extend(deferred)
            out.append(found.group(0))
            deferred, held = [], ""
        close(held + inner[done:])
        out.extend(deferred)
        return "".join(out)

    return TEXT_BLOCK_RE.sub(lift, text)


def _balanced(fragment):
    """Whether every element *fragment* opens is also closed in it."""
    depth = 0
    for closing, _name, empty in _TAG_RE.findall(fragment):
        if not empty:
            depth += -1 if closing else 1
    return depth == 0


def _append_single(bk, ident, fen, options):
    report = parse_fen(fen)
    if report.normalized is None:
        reasons = "; ".join(issue.message for issue in report.errors)
        print(f"That FEN could not be read: {reasons}")
        return 0, 0

    figure, was_new = _diagram_figure(bk, report.normalized, options, {})
    text = bk.readfile(ident)
    if "</body>" in text:
        text = text.replace("</body>", figure + "\n</body>", 1)
    else:
        text += figure
    bk.writefile(ident, text)
    return 1, 1 if was_new else 0


def _diagram_figure(bk, fen, options, cache):
    """Render, add to the manifest if new, and return the XHTML to inline."""
    result = render_svg(fen, options)
    basename = f"dg_{result.cache_key}.svg"

    if result.cache_key in cache:
        was_new = False
    else:
        existing = bk.basename_to_id(basename)
        if existing is None:
            bk.addfile(
                f"dg_{result.cache_key}",
                basename,
                result.svg,
                "image/svg+xml",
            )
            was_new = True
        else:
            was_new = False
        cache[result.cache_key] = basename

    stm = "b" if " b " in fen else "w"
    figure = (
        f'<figure class="cb-diagram" data-fen="{xml_escape(fen)}" data-stm="{stm}">'
        f'<img src="../Images/{basename}" alt="{xml_escape(result.alt_text)}"/>'
        "</figure>"
    )
    return figure, was_new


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
