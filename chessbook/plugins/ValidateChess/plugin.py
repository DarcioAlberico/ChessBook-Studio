#!/usr/bin/env python3

"""ValidateChess - check that the chess in the book is true.

Sigil's own validation answers "will this open?". This answers "does it say
what the author meant?", which is the failure a reader notices and no other
check in the pipeline looks for. A diagram whose position drifted from the move
above it is well-formed XHTML, passes epubcheck, opens in every reader, and is
wrong.

The checks and their severities are in chessbook/SPEC.md section 8.1 and the
reasoning behind each one is in ``sigil_chess.validate``. This file does no
checking of its own: it collects what the book contains, asks the core, and
turns the answers into results the Validation pane can double-click into.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

import sys

try:
    from sigil_chess.validate import validate_book
except ImportError as exc:  # pragma: no cover - installation problem
    print(f"ChessBook core not found: {exc}")
    print("This plugin needs ChessBook Studio, not stock Sigil.")
    raise

PROJECT_HREF = "chess/project.json"

#: Sigil's own severity names happen to match the core's. Mapped explicitly
#: anyway, so a rename on either side fails here rather than silently
#: reporting every issue as an error.
SEVERITY = {
    "error": "error",
    "warning": "warning",
    "info": "info",
}


def run(bk):
    documents = []
    for manifest_id, _href in bk.text_iter():
        documents.append({
            "bookpath": bk.id_to_bookpath(manifest_id),
            "text": bk.readfile(manifest_id),
        })

    stylesheets = []
    for manifest_id, _href in bk.css_iter():
        stylesheets.append({
            "bookpath": bk.id_to_bookpath(manifest_id),
            "text": bk.readfile(manifest_id),
        })

    # Every path the book carries, so a diagram pointing at a file that is not
    # there is caught. Taken from the manifest rather than the filesystem: a
    # file present on disk but absent from the manifest does not ship.
    files = [bk.id_to_bookpath(mid) for mid, _href, _mime in bk.manifest_iter()]

    report = validate_book(
        documents,
        files=files,
        stylesheets=stylesheets,
        declared_licences=_declared_licences(bk),
    )

    for issue in report.issues:
        bk.add_result(
            SEVERITY.get(issue.severity, "info"),
            issue.bookpath,
            issue.line,
            issue.message,
        )

    if not report.issues:
        bk.add_result("info", "", 0,
                      "No problems found in the chess.")
    else:
        print(f"{report.error_count} error(s), {report.warning_count} "
              f"warning(s), {report.info_count} note(s).")

    # A validation plugin's exit code says whether it ran, not whether the book
    # is clean -- returning non-zero on findings would report every book with a
    # note as a plugin failure.
    return 0


def _declared_licences(bk):
    """Fonts the author has recorded permission to redistribute.

    Read from ``chess/project.json`` under ``fonts.licensed``. A book with no
    project file declares nothing, which is the correct answer for a book that
    was not built by ChessBook Studio.
    """
    import json

    for raw in _project_files(bk):
        if isinstance(raw, bytes):
            raw = raw.decode("utf-8", errors="replace")
        try:
            project = json.loads(raw)
        except ValueError:
            return []
        return list((project.get("fonts") or {}).get("licensed") or [])
    return []


def _project_files(bk):
    """The project file's contents, wherever the book keeps it.

    Import PGN lists it in the manifest; Rebuild writes it outside.
    """
    for manifest_id, _href, _mime in bk.manifest_iter():
        if bk.id_to_bookpath(manifest_id).endswith(PROJECT_HREF):
            yield bk.readfile(manifest_id)
    for book_href in getattr(bk, "other_iter", list)():
        if book_href.endswith(PROJECT_HREF):
            yield bk.readotherfile(book_href)


def main():
    print("I reached main when I should not have\n")
    return -1


if __name__ == "__main__":
    sys.exit(main())
