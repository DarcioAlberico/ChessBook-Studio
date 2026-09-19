#!/usr/bin/env python3

"""ImportPGN - turn a PGN file into an EPUB.

Pick a PGN, get a book: one chapter per game, headers set as a game header
block, moves marked up with the ``cb-*`` contract, and a diagram wherever the
PGN asked for one with ``{[#]}``.

This is the Phase 1 importer. It proves the whole path end to end and produces
a genuinely usable book, but the New In Chess typography, chapter grouping and
generated indexes belong to Phase 3.

Anything the parser could not read is reported in the plugin's output window
rather than swallowed. A PGN with one broken game still gives you the rest.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

import os
import sys

try:
    from sigil_chess.core.pgn import parse_pgn_text, read_pgn_file
    from sigil_chess.layout.basic import BookOptions, build_book
    from sigil_chess.render.svg import RenderOptions
except ImportError as exc:  # pragma: no cover - installation problem
    print(f"ChessBook core not found: {exc}")
    print("This plugin needs ChessBook Studio, not stock Sigil.")
    raise

PREFS_DEFAULTS = {
    "last_dir": "",
    "notation_language": "en",
    "figurine": True,
    "diagram_size_mm": 45.0,
    "auto_diagram_every": 0,
}

MAX_REPORTED_ISSUES = 25


def run(bk):
    prefs = bk.getPrefs()
    for key, value in PREFS_DEFAULTS.items():
        prefs.setdefault(key, value)

    path = _ask_for_pgn(prefs.get("last_dir") or "")
    if not path:
        print("Cancelled.")
        return 0
    if not os.path.isfile(path):
        print(f"Not a file: {path}")
        return 1

    print(f"Reading {path}")
    report = _read_external_pgn(path)
    _report_issues(report)

    if not report.games:
        print("No games were found, so there is nothing to build.")
        return 1

    print(f"Read {report.game_count} game(s), encoding {report.encoding}.")

    options = BookOptions(
        title=_book_title(path, report),
        language=prefs.get("notation_language", "en"),
        notation_language=prefs.get("notation_language", "en"),
        figurine=bool(prefs.get("figurine", True)),
        auto_diagram_every=int(prefs.get("auto_diagram_every", 0) or 0),
        diagram=RenderOptions(size_mm=float(prefs.get("diagram_size_mm", 45.0))),
    )

    result = build_book(report.games, options)

    # An input plugin builds the book by writing its files out one by one; the
    # application takes the tree from there.
    for book_href, data in sorted(result.files.items()):
        bk.addotherfile(book_href, _sigil_payload(book_href, data))

    print(
        f"Built {result.game_count} chapter(s), {result.diagram_count} diagram(s) "
        f"from {result.unique_diagrams} unique position(s), "
        f"{result.total_bytes / 1024.0:.1f} KB."
    )

    prefs["last_dir"] = os.path.dirname(path)
    bk.savePrefs(prefs)
    return 0


def _sigil_payload(book_href, data):
    """Pass Unicode text to Sigil and retain binary assets as bytes."""
    if not isinstance(data, bytes):
        return data
    lowered = book_href.lower()
    text_suffixes = (".xhtml", ".html", ".css", ".xml", ".opf", ".ncx", ".json", ".pgn")
    if lowered.endswith(text_suffixes) or lowered.endswith(".svg"):
        text = data.decode("utf-8", errors="replace")
        if lowered.endswith((".xhtml", ".html", ".xml", ".svg")):
            return text.encode("ascii", errors="xmlcharrefreplace").decode("ascii")
        return text
    return data


def _read_external_pgn(path):
    """Read Cyrillic Windows PGNs correctly even with an older runtime."""
    with open(path, "rb") as handle:
        raw = handle.read()
    cp1251 = raw.decode("cp1251")
    cp1252 = raw.decode("cp1252", errors="replace")
    cyrillic = sum("\u0400" <= char <= "\u052f" for char in cp1251)
    if cyrillic >= 3 and not any("\u0400" <= char <= "\u052f" for char in cp1252):
        report = parse_pgn_text(cp1251, path=path)
        report.encoding = "cp1251"
        return report
    return read_pgn_file(path)


def _report_issues(report):
    if not report.issues:
        return
    errors = report.errors
    warnings = report.warnings
    print(
        f"The parser reported {len(errors)} error(s) and {len(warnings)} warning(s):"
    )
    for issue in (errors + warnings)[:MAX_REPORTED_ISSUES]:
        print(f"  [{issue.severity}] {issue.message}")
    remaining = len(report.issues) - MAX_REPORTED_ISSUES
    if remaining > 0:
        print(f"  ... and {remaining} more.")


def _book_title(path, report):
    """Name the book after the event when the games agree on one."""
    events = {g.event for g in report.games if g.event and g.event != "?"}
    if len(events) == 1:
        return events.pop()
    return os.path.splitext(os.path.basename(path))[0]


def _ask_for_pgn(start_dir):
    try:
        from plugin_utils import QtWidgets
    except ImportError:  # pragma: no cover - headless or old Sigil
        return input("Path to PGN file: ").strip()

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication(sys.argv)
    path, _filter = QtWidgets.QFileDialog.getOpenFileName(
        None,
        "Choose a PGN file",
        start_dir,
        "Chess games (*.pgn);;All files (*)",
    )
    del app
    return path


def main():
    print("This script is meant to be run as a Sigil plugin.")
    return -1


if __name__ == "__main__":
    sys.exit(main())
