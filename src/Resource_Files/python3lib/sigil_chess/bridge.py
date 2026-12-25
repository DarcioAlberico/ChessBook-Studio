"""The single entry point the C++ layer calls into.

``ChessRoutines`` on the C++ side does not import chess modules directly. It
calls the functions here, hands over a JSON string, and gets a JSON string back.
Keeping the boundary that narrow means the domain can be refactored freely
without touching Qt, and every call is trivially reproducible from a shell.

Every function follows the same contract:

* it takes and returns ``str`` (JSON), never Python objects;
* it never raises — failures come back as ``{"ok": false, "error": ...}``;
* the reply always carries ``schema``, so a stale core and a new binary notice
  each other instead of misreading fields.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import atexit
import json
import platform
import sys
import traceback
from collections.abc import Callable
from typing import Any

from sigil_chess import BRIDGE_SCHEMA, __version__
from sigil_chess._core import bridge_call

__all__ = [
    "apply_move_json",
    "book_options_json",
    "book_report_json",
    "build_book_json",
    "caret_position_json",
    "classify_game_json",
    "destinations_json",
    "diagnostics",
    "edit_game_json",
    "engine_analyse_game_json",
    "engine_analyse_json",
    "engine_close_json",
    "engine_plan_json",
    "engine_review_json",
    "engine_status_json",
    "engine_step_json",
    "export_book_json",
    "font_profiles_json",
    "font_sample_json",
    "game_to_pgn_json",
    "parse_epd_json",
    "parse_pgn_json",
    "piece_set_json",
    "position_json",
    "read_diagram_json",
    "render_diagram_json",
    "scan_diagrams_json",
    "setup_position_json",
    "tools_json",
    "translate_notation_json",
    "validate_book_json",
    "validate_fen_json",
]


def _reply(payload: dict[str, Any]) -> str:
    payload.setdefault("ok", True)
    payload["schema"] = BRIDGE_SCHEMA
    return json.dumps(payload, ensure_ascii=False)


def _failure(error: str, *, detail: str = "") -> str:
    return _reply({"ok": False, "error": error, "detail": detail})


def _guard(handler: Callable[..., dict[str, Any]], *args: Any) -> str:
    """Run *handler*, turning any exception into a structured reply.

    An unhandled exception here would surface as a Python traceback inside a Qt
    dialog, so the boundary swallows everything and reports it as data.
    """
    try:
        return _reply(handler(*args))
    except Exception as exc:  # the boundary must not leak
        return _failure(f"{type(exc).__name__}: {exc}", detail=traceback.format_exc())


def diagnostics() -> str:
    """Report what the embedded interpreter actually has available.

    This is the Phase 0 smoke test: if the packaging step forgot a dependency,
    this is where it shows up, with a name instead of an ImportError.
    """

    def run() -> dict[str, Any]:
        return {
            "core_version": __version__,
            "python": sys.version.split()[0],
            "platform": platform.platform(),
            "dependencies": _probe_dependencies(),
        }

    return _guard(run)


def _probe_dependencies() -> list[dict[str, Any]]:
    wanted = [
        ("chess", "python-chess", True),
        ("numpy", "NumPy", False),
        ("PIL", "Pillow", False),
        ("fontTools", "fontTools", False),
    ]
    found: list[dict[str, Any]] = []
    for module_name, display, required in wanted:
        entry: dict[str, Any] = {
            "module": module_name,
            "name": display,
            "required": required,
            "present": False,
            "version": None,
        }
        try:
            module = __import__(module_name)
            entry["present"] = True
            entry["version"] = str(
                getattr(module, "__version__", None) or getattr(module, "version", "")
            ) or None
        except ImportError as exc:
            entry["error"] = str(exc)
        found.append(entry)
    return found


def validate_fen_json(fen_text: str) -> str:
    """Validate a FEN. Returns the serialized ``FenReport``."""
    return bridge_call("validate_fen", json.dumps({"text": fen_text}))


def parse_epd_json(epd_text: str) -> str:
    """Parse an EPD line. Returns the serialized ``EpdRecord``."""
    return bridge_call("parse_epd", json.dumps({"text": epd_text}))


def translate_notation_json(request_json: str) -> str:
    """Translate SAN tokens between languages and notation styles.

    Request shape::

        {"tokens": ["Nf3", "Bb5"], "source": "en", "target": "pt",
         "figurine": false, "castling": "O-O"}
    """
    return bridge_call("translate_notation", request_json)


def parse_pgn_json(request_json: str) -> str:
    """Parse PGN text into serialized games.

    Request shape::

        {"text": "...", "path": "games.pgn", "headers_only": false}
        {"bytes_base64": "...", "path": "games.pgn", "headers_only": false}

    ``text`` is for PGN that is already Unicode -- the editor buffer, a sample
    typed into a dialog. A file read from disk must come as ``bytes_base64``
    so that ``detect_encoding`` sees the raw bytes: a Windows-1251 export from
    a Russian ChessBase or Chess Assistant decoded as UTF-8 on the C++ side
    arrives with every Cyrillic comment already turned into U+FFFD, and no
    amount of detection afterwards can bring the letters back.

    ``headers_only`` drops the move lists from the reply, which is what the
    import wizard wants when it is showing a table of 10,000 games and would
    otherwise ship megabytes across the bridge for nothing.
    """
    return bridge_call("parse_pgn", request_json)


def caret_position_json(request_json: str) -> str:
    """Which position is the caret in a PGN file looking at?

    Request shape::

        {"text": "...", "offset": 412}

    This is what makes the board in the PGN tab follow the cursor. It replays
    rather than searches, because a caret that jumped backwards past a
    variation cannot be resolved by looking at the text around it -- see
    ``sigil_chess.core.caret``.
    """
    return bridge_call("caret_position", request_json)


def render_diagram_json(request_json: str) -> str:
    """Render a position as SVG.

    Request shape::

        {"fen": "...", "options": {"size_mm": 45, "orientation": "white", ...}}

    Unknown option keys are ignored rather than refused, so a newer interface
    talking to an older core degrades instead of failing.
    """
    return bridge_call("render_diagram", request_json)


def piece_set_json(request_json: str = "{}") -> str:
    """The piece drawings, one standalone SVG each.

    The native board asks for this once and caches the renderers. It exists so
    that a position on screen and the same position in the finished book are
    the *same drawing* — a separate on-screen piece set would mean an author
    choosing a diagram they had never actually seen.

    Request shape::

        {"light": "#ffffff", "dark": "#000000", "outline": "#000000"}
    """
    return bridge_call("piece_set", request_json)


def position_json(request_json: str) -> str:
    """Everything the board needs to draw and rule on one position.

    Request shape::

        {"fen": "...", "legal_moves": true}

    The piece map is keyed by square name rather than sent as a FEN, because
    the widget draws squares and would otherwise have to parse a FEN on every
    repaint. ``legal_moves`` is optional: a board in setup mode does not need
    them and a position mid-edit may not even be legal.
    """
    return bridge_call("position", request_json)


def destinations_json(request_json: str) -> str:
    """Where a piece on one square may legally go.

    Request shape::

        {"fen": "...", "from": "e2"}

    This is what the widget highlights when a drag begins. ``promotions`` lists
    the destinations that would require choosing a piece, so the widget knows
    to raise the promotion chooser before committing rather than after.
    """
    return bridge_call("destinations", request_json)


def apply_move_json(request_json: str) -> str:
    """Play a move and report what it was.

    Request shape::

        {"fen": "...", "from": "e7", "to": "e8", "promotion": "q"}
        {"fen": "...", "uci": "e7e8q"}

    An illegal move is reported as ``{"legal": false}`` with a reason, not
    raised: the widget asks this on every drop, and a user dragging a piece
    somewhere silly is normal input rather than an error.

    ``needs_promotion`` is the case that matters for the interface — a pawn
    landing on the last rank with no piece named. The widget must ask before it
    can commit, and this is how it finds out.
    """
    return bridge_call("apply_move", request_json)


def setup_position_json(request_json: str) -> str:
    """Validate a position being assembled by hand.

    Request shape::

        {"pieces": {"e1": "K", "e8": "k"}, "turn": "w",
         "castling": "KQkq", "en_passant": "-"}

    Setup mode builds a position square by square, so most intermediate states
    are illegal — one king, kings adjacent, a pawn on the first rank. Those are
    reported as issues rather than refused, because a user is allowed to place
    the white king before the black one.
    """
    return bridge_call("setup_position", request_json)


def edit_game_json(request_json: str) -> str:
    """Restructure a game tree: promote, demote, delete, annotate.

    Request shape::

        {"game": {...}, "operation": "promote", "path": [2, 0, 0],
         "text": "...", "nags": [1, 14], "before": false}

    One entry point rather than six, because the caller is a move list acting
    on a selection and the reply is always the same: the edited game and where
    to put the cursor. A refused edit comes back with ``ok`` true and the
    operation's own ``ok`` false — the call succeeded, the edit did not.
    """
    return bridge_call("edit_game", request_json)


def game_to_pgn_json(request_json: str) -> str:
    """Write a serialized game back out as PGN text.

    Request shape::

        {"game": {...}, "wrap": 80}

    The other half of ``parse_pgn_json``. It exists so that an edit made to the
    game tree -- an annotation the engine suggested and a reviewer accepted --
    can be written back into the ``.pgn`` the author is editing, rather than
    living only in a panel until the window closes.
    """
    return bridge_call("game_to_pgn", request_json)


def classify_game_json(request_json: str) -> str:
    """Opening, ending and themes for one game.

    Request shape::

        {"game": {...serialized Game...}, "derive_themes": true}

    This is what the game-properties panel and the reports show, and it is one
    call rather than three because the caller wants all of it at once and each
    one replays the game.
    """
    return bridge_call("classify_game", request_json)


def build_book_json(request_json: str) -> str:
    """Build a whole book. Returns the file map, base64 for anything binary.

    Request shape::

        {"games": [...], "spec": {...}, "cache_path": "..."}

    This can run for minutes on a large book, so it must never be called from
    the UI thread — see the note on ``ChessRoutines``. ``cache_path`` opts into
    the incremental rebuild; without it every build is a full one.
    """
    return bridge_call("build_book", request_json)


def export_book_json(request_json: str) -> str:
    """Assemble an open book as HTML, for saving or for printing to PDF.

    Request shape::

        {"files": {"OEBPS/content.opf": {"text": "..."},
                   "OEBPS/Images/dg_1.svg": {"text": "..."},
                   "OEBPS/Images/photo.png": {"base64": "..."}},
         "title": "…", "language": "pt", "mode": "single"}

    ``mode`` is ``single`` for one self-contained file, ``printable`` for the
    same document with its images beside it (what the PDF is made from), or
    ``folder`` for a tree with the EPUB packaging removed.

    The PDF is made by printing the ``single`` output, so the file a user saves
    and the file the PDF comes from are the same bytes. A second layout engine
    for print is how a project ends up with a PDF whose variations are roman
    and an EPUB whose variations are italic, and nobody able to say which one
    is the book.
    """
    return bridge_call("export_book", request_json)


def book_options_json(request_json: str = "{}") -> str:
    """Everything a book-settings dialog needs to offer, and the defaults.

    The alternative was to write the same lists again in C++, where they would
    be right on the day they were written. A template added to the core would
    then be invisible to the interface until somebody remembered to add it
    twice; asking is how the two stay in step.

    Reply shape::

        {"templates": [{"id": "nic-classic", "name": "...",
                        "description": "..."}],
         "indexes": [...], "diagram_modes": [...],
         "notation_languages": [...], "font_profiles": [...],
         "chapter_modes": [...], "defaults": {...}}
    """
    return bridge_call("book_options", request_json)


def tools_json(request_json: str = "{}") -> str:
    """List the shared user-facing ChessBook tools.

    The native UI and automation can discover the same tool names as the
    command-line and plugin callers without duplicating a catalog in C++.
    """
    return bridge_call("tools", request_json)


def font_profiles_json(request_json: str = "{}") -> str:
    """Every chess font profile, with what is known about redistributing it.

    Reply shape::

        {"profiles": [{"id": "chess-merida", "display_name": "...",
                       "family": "Chess Merida", "license": "...",
                       "bundled": false, "installed": true,
                       "symbol_encoded": true, "source_file": "...",
                       "path": "...", "user": false}],
         "user_dir": "..."}

    ``installed`` asks the machine, not the profile: a profile describes a
    font's encoding and says nothing about whether the font is here. A profile
    for a font nobody has is the commonest reason a font-mode diagram renders
    as a column of letters, and it is worth being able to see at a glance.
    """
    return bridge_call("font_profiles", request_json)


def font_sample_json(request_json: str) -> str:
    """One position set in one chess font, as XHTML and CSS.

    Request shape::

        {"fen": "...", "profile": "chess-merida", "border": "thin"}

    The font manager shows this. It is the real renderer rather than a picture
    of one, so a profile whose square map is wrong looks wrong here -- which
    is the only place anyone would notice before the book was built.
    """
    return bridge_call("font_sample", request_json)


def book_report_json(request_json: str) -> str:
    """Inventory the book's chess. @see :mod:`sigil_chess.report`

    Request shape::

        {"documents": [{"bookpath": "...", "text": "..."}],
         "stylesheets": [...],
         "files": [{"bookpath": "...", "bytes": 4211}]}

    ``files`` carries sizes because the size of a diagram is a property of the
    file and the document that uses it cannot say what it is.
    """
    return bridge_call("book_report", request_json)


def validate_book_json(request_json: str) -> str:
    """Check a book's chess. @see :mod:`sigil_chess.validate`

    Request shape::

        {"documents": [{"bookpath": "...", "text": "..."}],
         "stylesheets": [{"bookpath": "...", "text": "..."}],
         "files": ["OEBPS/Images/dg_8f2c.svg", ...],
         "declared_licences": ["merida"]}

    Returns the issues with a count of each severity. epubcheck proves the
    book will open; this proves the chess in it is true, which is the failure
    a reader notices and no validator upstream of here looks for.
    """
    return bridge_call("validate_book", request_json)


def read_diagram_json(request_json: str) -> str:
    """Read a position out of an image. @see :mod:`sigil_chess.vision`

    Request shape::

        {"path": "C:/.../Images/dg_04.png",
         "orientation": "auto",
         "caption": "Black to play and win",
         "region": {"top": 12, "left": 8, "height": 400, "width": 400}}

    ``region`` is optional and is how the review dialog's adjustable rectangle
    reaches here: when the board could not be found automatically, the user
    draws it and the same reading runs on that crop instead of the whole file.

    The reply carries every square with its own confidence, not just the FEN,
    because the dialog colours the uncertain ones and lets them be corrected
    one at a time. It also says, per field, whether the value was read or
    inferred — §6.3 is explicit that the interface must never present a guessed
    field as though it had been found in the picture.
    """
    return bridge_call("read_diagram", request_json)


def scan_diagrams_json(request_json: str) -> str:
    """Read every image in the book, worst first. @see :mod:`sigil_chess.vision.batch`

    Request shape::

        {"images": [{"bookpath": "OEBPS/Images/dg_04.png",
                     "path": "C:/.../Images/dg_04.png",
                     "caption": "White to move",
                     "bytes": 48211}],
         "orientation": "auto"}

    Paths rather than bytes: Sigil keeps the book unpacked in a working folder,
    so the caller already has real files and moving a book's worth of images
    through a JSON string would cost more than the recognition does.

    This one runs for about a minute over a two-hundred-diagram book. It is the
    reason the C++ side dispatches to a worker thread — see the note on
    ``ChessRoutines``.
    """
    return bridge_call("scan_diagrams", request_json)


def engine_status_json(request_json: str = "{}") -> str:
    """What engines this machine has, and which one would be used.

    Request shape::

        {"path": "C:/Tools/stockfish.exe", "args": [], "probe_all": true,
         "rescan": false}

    ``path`` is what the user configured, and is reported first even when it
    does not work: a path somebody typed and that fails is a message, not an
    entry to drop. With ``probe_all`` false only that one is handshaked, which
    is the cheap answer to "is anything installed" that the menu needs.

    Never an error reply. A machine with no engine is a normal machine, and it
    comes back as ``{"available": false}`` — absence degrades gracefully:
    absence degrades gracefully rather than raising.
    """
    return bridge_call("engine_status", request_json)


def engine_analyse_json(request_json: str) -> str:
    """Evaluate one position.

    Request shape::

        {"fen": "...", "options": {"path": "...", "threads": 2, "hash_mb": 128},
         "limit": {"movetime_ms": 500, "depth": 0}, "multipv": 3}

    This is what the evaluation bar in the chess pane calls, once per position
    the author looks at. It blocks for ``movetime_ms``, so the caller keeps
    that short and asks again rather than asking for a long search.
    """
    return bridge_call("engine_analyse", request_json)


def engine_plan_json(request_json: str) -> str:
    """The positions analysing a game would have to look at. No engine needed.

    Request shape::

        {"game": {...}, "include_variations": true, "max_depth": 2,
         "max_moves": 0}

    Called before the run starts, so the progress bar knows its length. The
    position list is deduplicated: two consecutive main-line moves share the
    position between them, and searching it twice would double a forty-move
    game for nothing.
    """
    return bridge_call("engine_plan", request_json)


def engine_step_json(request_json: str) -> str:
    """Analyse one position from a plan. One turn of the interface's loop.

    Request shape: the same as :func:`engine_analyse_json`. It is a separate
    entry point because it means something different — one unit of a job the
    caller is driving — and because a future version can cache across steps
    here without changing what the evaluation bar does.
    """
    return bridge_call("engine_step", request_json)


def engine_review_json(request_json: str) -> str:
    """Judge a game from a plan and the evaluations collected for it.

    Request shape::

        {"game": {...}, "plan": {...},
         "evaluations": {"<fen>": {...analysis reply...}},
         "thresholds": {"blunder": 20.0}, "max_diagrams": 8}

    Pure: no engine is started and none has to be installed. That is what lets
    the whole judgement layer — every threshold, every suggested NAG — be
    covered by tests that run in the CI container.
    """
    return bridge_call("engine_review", request_json)


def engine_analyse_game_json(request_json: str) -> str:
    """Plan, search and judge a whole game in one call.

    Request shape::

        {"game": {...}, "options": {...}, "limit": {...}, "multipv": 2,
         "include_variations": true, "thresholds": {...}}

    Blocks for as long as the whole game takes — forty moves at half a second
    is under a minute, a survey with variations is several. Never call it from
    an interface thread; it is here for the plugin and Automate paths, which
    have nobody watching a progress bar.

    An engine this call had to start is shut down before it returns: a script
    that left it running would never exit. One that was already running with
    the same options belongs to whoever started it and is left alone.
    """
    return bridge_call("engine_analyse_game", request_json)


def engine_close_json(request_json: str = "{}") -> str:
    """Shut the engine process down. Safe when there is none running."""
    return bridge_call("engine_close", request_json)


# The core keeps an engine running between calls, and must not leave it behind.
atexit.register(bridge_call, "engine_close", "{}")
