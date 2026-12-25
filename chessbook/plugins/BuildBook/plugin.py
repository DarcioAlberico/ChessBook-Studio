#!/usr/bin/env python3

"""BuildBook - rebuild the whole book from the PGN it carries.

This is the Phase 3 pipeline made clickable. A book built by ChessBook Studio
keeps its source inside it — ``chess/games/*.pgn`` and ``chess/project.json`` —
so the plugin needs nothing from the user to reproduce the book: it reads the
games back out, applies the project settings, and replaces the generated
chapters, diagrams and indexes.

That is what makes the format editable rather than a one-way export. Change the
template or the diagram size, run this, and the book is rebuilt around the same
games. Change a game's PGN in the book and only that game is typeset again — the
build cache keys on each game's content, so a rebuild of a large book is a
fraction of a second rather than a full run.

**Only generated files are replaced.** Anything the author added — a preface,
their own stylesheet, a cover — is left alone. The generated set is identified
by name, and a file the plugin did not write is never deleted.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

import json
import os
import sys

try:
    from sigil_chess.core.pgn import read_pgn_bytes, read_pgn_file
    from sigil_chess.core.translation import restore_game
    from sigil_chess.layout.book import BookSpec, build
    from sigil_chess.layout.cache import BuildCache
    from sigil_chess.layout.chapters import (
        is_protected,
        restore_diagrams,
        restore_headers,
    )
    from sigil_chess.layout.indexes import INDEX_KINDS
    from sigil_chess.layout.package import file_role, place_file, safe_id
    from sigil_chess.layout.templates import TEMPLATES, available_templates
    from sigil_chess.plugin_ui import ask_for_pgn
except ImportError as exc:  # pragma: no cover - installation problem
    print(f"ChessBook core not found: {exc}")
    print("This plugin needs ChessBook Studio, not stock Sigil.")
    raise

PROJECT_HREF = "chess/project.json"
GAMES_PREFIX = "chess/games/"
XHTML_SUFFIXES = (".xhtml", ".html", ".htm")

CACHE_NAME = "buildcache.json"
MAX_REPORTED_ISSUES = 25


def run(bk):
    prefs = bk.getPrefs()

    spec, source = _load_project(bk)
    # A translated EPUB may have had its source folder removed by an older
    # export step.  In that case do not open the PGN chooser before trying the
    # direct XHTML recovery path below.
    protected = _has_protected_xhtml(bk)
    sources = _game_sources(bk)
    if sources or not protected:
        games, issues, lossy = _load_games(bk, prefs, sources)
    else:
        games, issues, lossy = [], [], []
    _report_issues(issues)
    if not games:
        # Recovery edits the chapters, so it is only for a book that carries
        # the marks of a translation -- not for a cancelled file chooser.
        if protected and _recover(bk):
            return 0
        print("No games found, so there is nothing to build.")
        print(
            f"Add a PGN under {GAMES_PREFIX} in the book, or choose one when asked."
        )
        return 1

    print(f"{len(games)} game(s), settings from {source}.")

    chosen = _ask_for_settings(spec, prefs)
    if chosen is None:
        print("Cancelled.")
        return 0
    spec = chosen

    # A translation-prepared book carries protected metadata in its internal
    # PGN. Finalizing restores it and produces the requested Chess Merida
    # diagrams in one explicit rebuild operation.
    if spec.translation_mode:
        games = [restore_game(game) for game in games]
        spec.translation_mode = False
        spec.diagram_mode = "font"
        spec.font_profile = "chessmerida"
        spec.embed_font = True
        print("Finalizing translation: restoring headers and Chess Merida diagrams.")

    cache = _load_cache(bk, prefs)
    result = build(games, spec, cache=cache)
    _save_cache(prefs, cache)

    removed = _remove_generated(bk)
    written = _write(bk, result)
    _retire_sources(bk, sources, lossy, result)

    print(
        f"Rebuilt {result.game_count} game(s) in {result.chapter_count} chapter(s): "
        f"{result.diagram_count} diagram(s) from {result.unique_diagrams} unique "
        f"position(s), {result.index_count} index(es)."
    )
    print(f"Replaced {removed} generated file(s) with {written}.")
    if result.cache_stats:
        stats = result.cache_stats
        print(
            f"Cache: {stats['hits']} game(s) reused, {stats['misses']} rebuilt."
        )
    for warning in result.warnings:
        print(f"  [warning] {warning}")

    prefs["last_template"] = spec.template
    prefs["last_diagram_mode"] = spec.diagram_mode
    bk.savePrefs(prefs)
    return 0


# --------------------------------------------------------------------------
# Reading the book
# --------------------------------------------------------------------------


def _recover(bk):
    """Repair what can be repaired in a book without its PGN. True if it did."""
    recovered = _recover_protected_xhtml(bk)
    diagrams = _recover_diagrams_from_xhtml(bk)
    if recovered:
        print(f"Recovered {recovered} protected header value(s) directly in the XHTML.")
        print(
            "This EPUB has no embedded PGN, so headers were restored but "
            f"{diagrams} diagram(s) were recovered from existing FEN data."
        )
    elif diagrams:
        print(f"Recovered {diagrams} diagram(s) from existing FEN data.")
    return bool(recovered or diagrams)


def _load_project(bk):
    """The BookSpec stored in the book, or a default one.

    A project file that does not parse is reported and ignored rather than
    fatal: the author can still rebuild with defaults and fix the file after.
    """
    found = next((item for item in _files(bk) if file_role(item[0]) == "project"), None)
    if found is None:
        return BookSpec(), "defaults (no project.json in this book)"
    try:
        return BookSpec.from_project(json.loads(_read(bk, found))), PROJECT_HREF
    except (ValueError, TypeError) as exc:
        print(f"{PROJECT_HREF} could not be read ({exc}); using defaults.")
        return BookSpec(), "defaults"


# A file of the book is ``(bookpath, manifest id)``; the id is None for one
# kept outside the manifest, which Sigil reads through other calls.


def _files(bk):
    """Every file of the book, listed in the manifest or not."""
    found = [(href, None) for href in _other_files(bk)]
    if hasattr(bk, "manifest_iter"):
        found += [
            (bk.id_to_bookpath(ident), ident) for ident, _h, _m in bk.manifest_iter()
        ]
    return sorted(found, key=lambda item: item[0])


def _read(bk, item):
    path, ident = item
    return bk.readotherfile(path) if ident is None else bk.readfile(ident)


def _game_sources(bk):
    """``[(file, contents as bytes)]`` for every PGN the book carries."""
    sources = []
    for item in _files(bk):
        if file_role(item[0]) != "games":
            continue
        try:
            data = _read(bk, item)
        except Exception as exc:
            print(f"Could not read {item[0]}: {exc}")
            continue
        sources.append((item, data.encode("utf-8") if isinstance(data, str) else data))
    return sources


def _load_games(bk, prefs, sources):
    """Games from the book's own PGN, or from a file the user picks.

    The third value lists the sources the parser could not read in full.
    """
    collected = []
    issues = []
    lossy = []
    for item, data in sources:
        report = read_pgn_bytes(data, path=item[0])
        collected.extend(report.games)
        issues.extend(report.issues)
        if report.losses:
            lossy.append(item[0])

    if collected:
        return collected, issues, lossy

    path = ask_for_pgn("This book carries no PGN — choose one", prefs.get("last_dir") or "")
    if not path or not os.path.isfile(path):
        return [], issues, lossy
    report = read_pgn_file(path)
    print(f"Read {report.game_count} game(s), encoding {report.encoding}.")
    prefs["last_dir"] = os.path.dirname(path)
    return report.games, list(issues) + list(report.issues), lossy


def _retire_sources(bk, sources, lossy, result):
    """Remove the PGN files whose games now live in the rebuilt ones.

    Left in place they would be read again next time, and the book would grow a
    second copy of every game. A file the parser could not read in full is kept
    under another name, because what it could not read is nowhere else.
    """
    built = (place_file(href, b"") for href in result.files)
    written = {file.path for file in built if file and file_role(file.path) == "games"}
    if not written:  # the book keeps no source, so nothing replaces these
        return
    for item, data in sources:
        path, ident = item
        if path in lossy:
            kept = _keep_copy(bk, path, data)
            print(f"{path} was not read in full; the original is kept as {kept}.")
        if path[path.find("chess/games/"):] not in written:
            if ident is None:
                bk.deleteotherfile(path)
            else:
                bk.deletefile(ident)


def _keep_copy(bk, path, data):
    """Save *data* beside *path* under a name no rebuild reads."""
    taken = {href for href, _ident in _files(bk)}
    name, number = f"{path}.orig", 1
    while name in taken:
        number += 1
        name = f"{path}.orig{number}"
    bk.addotherfile(name, data)
    return name


def _other_files(bk):
    try:
        return list(bk.other_iter())
    except Exception:
        return []


def _chapters(bk):
    """``(manifest id, text)`` of every chapter that can be read."""
    for ident, href in list(bk.text_iter()):
        if not href.lower().endswith(XHTML_SUFFIXES):
            continue
        try:
            text = bk.readfile(ident)
        except Exception as exc:
            print(f"Could not read {href}: {exc}")
            continue
        yield ident, text.decode("utf-8", errors="replace") if isinstance(text, bytes) else text


def _has_protected_xhtml(bk):
    return any(is_protected(text) for _ident, text in _chapters(bk))


def _recover_protected_xhtml(bk):
    """Restore the protected headers when the source PGN was removed.

    Translation services can leave a generated book with its protected header
    values in the XHTML while removing the ``chess/`` source folder.  That
    book cannot be typeset again, but what it hides is still enough to recover
    the displayed metadata without touching editorial prose.
    """
    recovered = 0
    for ident, text in _chapters(bk):
        text, restored = restore_headers(text)
        if restored:
            bk.writefile(ident, text)
            recovered += restored
    return recovered


def _recover_diagrams_from_xhtml(bk):
    """Insert one Chess Merida diagram below each header using existing FEN."""
    recovered = 0
    for ident, text in _chapters(bk):
        chapter = restore_diagrams(text)
        if not chapter.placed:
            continue
        if not recovered:
            _add_chessmerida_font(bk)
            _add_chessmerida_css(bk, chapter.css)
        bk.writefile(ident, chapter.text)
        recovered += chapter.placed
    return recovered


def _add_chessmerida_font(bk):
    """Embed the locally installed Chess Merida font when available."""
    candidates = [
        os.path.join(os.path.dirname(__file__), "..", "ChessMeridaOCR", "ChessMerida.ttf"),
        os.path.join(os.path.dirname(__file__), "ChessMerida.ttf"),
    ]
    for candidate in candidates:
        if os.path.isfile(candidate):
            try:
                existing = bk.basename_to_id("chessmerida.ttf")
                if existing is None:
                    with open(candidate, "rb") as stream:
                        bk.addfile("chessmerida_font", "chessmerida.ttf", stream.read(), "font/ttf")
                return True
            except (OSError, Exception) as exc:
                print(f"Could not embed Chess Merida: {exc}")
                return False
    print("Chess Merida.ttf was not found; the recovered boards need the font installed in the reader.")
    return False


def _add_chessmerida_css(bk, css):
    for ident, href in bk.css_iter():
        if file_role(href) != "generated":
            continue
        try:
            current = bk.readfile(ident)
            if isinstance(current, bytes):
                current = current.decode("utf-8", errors="replace")
            if ".cb-font-board" not in current:
                bk.writefile(ident, current + "\n" + css)
            return True
        except Exception as exc:
            print(f"Could not add Chess Merida CSS: {exc}")
            return False
    try:
        bk.addfile("chessmerida_css", "chessmerida.css", css, "text/css")
        return True
    except Exception as exc:
        print(f"Could not add Chess Merida CSS: {exc}")
        return False


# --------------------------------------------------------------------------
# Writing the book
# --------------------------------------------------------------------------


def _remove_generated(bk):
    """Delete the files a previous build wrote. Returns how many went.

    Matching is by the names a build gives, so a chapter the author wrote by
    hand and called ``preface.xhtml`` survives, and so does an image they added.
    A diagram that is still needed is written again immediately afterwards under
    the same content-addressed name.
    """
    removed = 0
    for listed in (bk.text_iter, bk.image_iter, bk.css_iter):
        for ident, href in list(listed()):
            if file_role(href) == "generated":
                bk.deletefile(ident)
                removed += 1
    return removed


def _write(bk, result):
    """Add the freshly built files back into the book.

    The EPUB the builder produces is a whole container; only its content goes
    in, since the OPF, NAV and container.xml belong to the application.
    """
    written = 0
    # Where the book already keeps its chess files: in a book built by Import
    # PGN that is the manifest, under the OPF's folder.
    held = {}
    folder = None
    for path, ident in _files(bk):
        at = path.find("chess/")
        if at >= 0:
            held[path[at:]] = (path, ident)
            if ident is not None:
                folder = path[:at]
    for book_href in sorted(result.files):
        file = place_file(book_href, result.files[book_href])
        if file is None:
            continue
        basename = os.path.basename(file.path)
        existing = held.get(file.path)

        if file.media_type is not None:
            # A font is not deleted beforehand -- the author may use it too --
            # so a rebuild replaces the one that is there.
            font = bk.basename_to_id(basename) if file.path.startswith("Fonts/") else None
            if font is None:
                bk.addfile(safe_id(basename), basename, file.data, file.media_type)
            else:
                bk.writefile(font, file.data)
        elif existing and existing[1] is not None:
            bk.writefile(existing[1], file.data)
        elif folder is not None and not existing:
            mime = (
                "application/x-chess-pgn" if basename.endswith(".pgn")
                else "application/json"
            )
            bk.addbookpath(safe_id(basename), folder + file.path, file.data, mime)
        else:
            # chess/games/*.pgn and chess/project.json
            _replace_other(bk, existing[0] if existing else file.path, file.data)
        written += 1
    return written


def _replace_other(bk, book_href, data):
    """Write a non-manifest file, adding it if it is not there yet.

    Sigil's wrapper distinguishes writing an existing file from adding a new
    one and raises on the wrong call, so both are tried. The delete in between
    covers a file the container knows about but will not let us overwrite.
    """
    import contextlib

    try:
        bk.writeotherfile(book_href, data)
    except Exception:
        with contextlib.suppress(Exception):
            bk.deleteotherfile(book_href)
        bk.addotherfile(book_href, data)


# --------------------------------------------------------------------------
# Build cache
# --------------------------------------------------------------------------


def _cache_path(prefs):
    """Beside the plugin's own preferences file.

    ``JSONPrefs`` exposes the path it writes to, which is the one directory a
    plugin is meant to own. Nothing here is essential — an unreachable cache
    means a full build, never a failed one.
    """
    location = getattr(prefs, "file_path", "")
    if not location:
        return ""
    return os.path.join(os.path.dirname(location), CACHE_NAME)


def _load_cache(bk, prefs):
    """The cache from the last run, or an empty one."""
    if not prefs.get("use_cache", True):
        return None
    path = _cache_path(prefs)
    return BuildCache.load(path) if path else BuildCache()


def _save_cache(prefs, cache):
    if cache is None:
        return
    path = _cache_path(prefs)
    if not path:
        return
    try:
        cache.save(path)
    except OSError as exc:
        print(f"Could not save the build cache ({exc}); the next build will be full.")


# --------------------------------------------------------------------------
# Reporting and UI
# --------------------------------------------------------------------------


def _report_issues(issues):
    if not issues:
        return
    errors = [i for i in issues if i.severity == "error"]
    print(f"The parser reported {len(errors)} error(s) and {len(issues) - len(errors)} warning(s):")
    for issue in issues[:MAX_REPORTED_ISSUES]:
        print(f"  [{issue.severity}] {issue.message}")
    remaining = len(issues) - MAX_REPORTED_ISSUES
    if remaining > 0:
        print(f"  ... and {remaining} more.")


def _ask_for_settings(spec, prefs):
    """Confirm the build settings. Returns None if the user cancels."""
    try:
        from plugin_utils import QtWidgets
    except ImportError:  # pragma: no cover - headless
        return spec

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication(sys.argv)
    dialog = _SettingsDialog(spec)
    accepted = dialog.exec()
    chosen = dialog.result_spec() if accepted else None
    del app
    return chosen


try:
    from plugin_utils import QtWidgets

    class _SettingsDialog(QtWidgets.QDialog):
        """Template, diagram mode and index selection for the rebuild."""

        DIAGRAM_MODES = ("svg", "font", "font-with-svg-fallback")

        def __init__(self, spec):
            super().__init__()
            self._spec = spec
            self.setWindowTitle("Rebuild book")

            form = QtWidgets.QFormLayout()

            self.template = QtWidgets.QComboBox()
            for identifier in available_templates():
                self.template.addItem(
                    f"{TEMPLATES[identifier].display_name} ({identifier})", identifier
                )
            self._select(self.template, spec.template)
            form.addRow("Template:", self.template)

            self.mode = QtWidgets.QComboBox()
            for value in self.DIAGRAM_MODES:
                self.mode.addItem(value, value)
            self._select(self.mode, spec.diagram_mode)
            form.addRow("Diagrams:", self.mode)

            self.size = QtWidgets.QDoubleSpinBox()
            self.size.setRange(0.0, 200.0)
            self.size.setSuffix(" mm")
            self.size.setSpecialValueText("template default")
            self.size.setValue(spec.diagram_size_mm)
            form.addRow("Diagram size:", self.size)

            self.auto = QtWidgets.QSpinBox()
            self.auto.setRange(0, 200)
            self.auto.setSpecialValueText("only where asked")
            self.auto.setValue(spec.auto_diagram_every)
            form.addRow("Diagram every:", self.auto)

            self.indexes = {}
            index_box = QtWidgets.QGroupBox("Indexes")
            index_layout = QtWidgets.QVBoxLayout()
            for kind in INDEX_KINDS:
                check = QtWidgets.QCheckBox(kind)
                check.setChecked(kind in spec.indexes)
                self.indexes[kind] = check
                index_layout.addWidget(check)
            index_box.setLayout(index_layout)

            self.keep_source = QtWidgets.QCheckBox(
                "Keep the source PGN inside the book (needed to rebuild again)"
            )
            self.keep_source.setChecked(spec.keep_source)

            buttons = QtWidgets.QDialogButtonBox(
                QtWidgets.QDialogButtonBox.StandardButton.Ok
                | QtWidgets.QDialogButtonBox.StandardButton.Cancel
            )
            buttons.accepted.connect(self.accept)
            buttons.rejected.connect(self.reject)

            layout = QtWidgets.QVBoxLayout()
            layout.addLayout(form)
            layout.addWidget(index_box)
            layout.addWidget(self.keep_source)
            layout.addWidget(buttons)
            self.setLayout(layout)

        @staticmethod
        def _select(combo, value):
            position = combo.findData(value)
            if position >= 0:
                combo.setCurrentIndex(position)

        def result_spec(self):
            """The spec with the dialog's choices applied.

            Everything not on the dialog — player aliases, chapter rule,
            notation language — is carried over untouched from the project
            file, so a setting made elsewhere is not silently reset here.
            """
            spec = self._spec
            spec.template = self.template.currentData()
            spec.diagram_mode = self.mode.currentData()
            spec.diagram_size_mm = float(self.size.value())
            spec.auto_diagram_every = int(self.auto.value())
            spec.indexes = [k for k, box in self.indexes.items() if box.isChecked()]
            spec.keep_source = bool(self.keep_source.isChecked())
            return spec

except ImportError:  # pragma: no cover - headless
    _SettingsDialog = None


def main():
    print("This script is meant to be run as a Sigil plugin.")
    return -1


if __name__ == "__main__":
    sys.exit(main())
