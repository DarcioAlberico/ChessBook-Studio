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

import json
import platform
import sys
import traceback
from collections.abc import Callable
from typing import Any

from sigil_chess import BRIDGE_SCHEMA, __version__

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


# --------------------------------------------------------------------------
# Diagnostics
# --------------------------------------------------------------------------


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


# --------------------------------------------------------------------------
# Domain calls
# --------------------------------------------------------------------------


def validate_fen_json(fen_text: str) -> str:
    """Validate a FEN. Returns the serialized ``FenReport``."""

    def run(text: str) -> dict[str, Any]:
        from sigil_chess.core.fen import validate_fen

        return {"report": validate_fen(text).to_dict()}

    return _guard(run, fen_text)


def parse_epd_json(epd_text: str) -> str:
    """Parse an EPD line. Returns the serialized ``EpdRecord``."""

    def run(text: str) -> dict[str, Any]:
        from sigil_chess.core.fen import parse_epd

        return {"record": parse_epd(text).to_dict()}

    return _guard(run, epd_text)


def translate_notation_json(request_json: str) -> str:
    """Translate SAN tokens between languages and notation styles.

    Request shape::

        {"tokens": ["Nf3", "Bb5"], "source": "en", "target": "pt",
         "figurine": false, "castling": "O-O"}
    """

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core.san import detect_language, translate_san

        request = json.loads(raw)
        tokens = list(request.get("tokens") or [])
        source = request.get("source") or detect_language(tokens)
        target = request.get("target") or "en"
        figurine = bool(request.get("figurine"))
        castling = request.get("castling") or "O-O"

        return {
            "source": source,
            "target": target,
            "tokens": [
                translate_san(
                    token,
                    source=source,
                    target=target,
                    figurine=figurine,
                    castling=castling,
                )
                for token in tokens
            ],
        }

    return _guard(run, request_json)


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

    def run(raw: str) -> dict[str, Any]:
        import base64

        from sigil_chess.core.pgn import parse_pgn_text, read_pgn_bytes

        request = json.loads(raw)
        path = request.get("path") or ""
        if request.get("bytes_base64"):
            data = base64.b64decode(request["bytes_base64"])
            report = read_pgn_bytes(data, path=path)
        else:
            report = parse_pgn_text(request.get("text") or "", path=path)
        payload = report.to_dict()
        if request.get("headers_only"):
            for game in payload["games"]:
                game["ply_count"] = len(game.get("moves") or [])
                game.pop("moves", None)
        return {"report": payload}

    return _guard(run, request_json)


def caret_position_json(request_json: str) -> str:
    """Which position is the caret in a PGN file looking at?

    Request shape::

        {"text": "...", "offset": 412}

    This is what makes the board in the PGN tab follow the cursor. It replays
    rather than searches, because a caret that jumped backwards past a
    variation cannot be resolved by looking at the text around it -- see
    ``sigil_chess.core.caret``.
    """

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core.caret import resolve_caret

        request = json.loads(raw)
        result = resolve_caret(
            request.get("text") or "", int(request.get("offset") or 0)
        )
        return result.to_dict()

    return _guard(run, request_json)


def render_diagram_json(request_json: str) -> str:
    """Render a position as SVG.

    Request shape::

        {"fen": "...", "options": {"size_mm": 45, "orientation": "white", ...}}

    Unknown option keys are ignored rather than refused, so a newer interface
    talking to an older core degrades instead of failing.
    """

    def run(raw: str) -> dict[str, Any]:
        from dataclasses import fields

        from sigil_chess.render.svg import RenderOptions, render_svg

        request = json.loads(raw)
        supplied = dict(request.get("options") or {})
        allowed = {f.name for f in fields(RenderOptions)}
        options = RenderOptions(
            **{k: v for k, v in supplied.items() if k in allowed}
        )
        ignored = sorted(set(supplied) - allowed)

        result = render_svg(request.get("fen") or "", options)
        payload = result.to_dict()
        if ignored:
            payload["ignored_options"] = ignored
        return payload

    return _guard(run, request_json)


# --------------------------------------------------------------------------
# Board interaction
#
# These exist for the native board widget. It owns pixels and mouse events and
# knows nothing about chess: every question about legality, promotion or game
# state is asked here. That keeps a single implementation of the rules — the
# one the book was typeset with — rather than a second, subtly different one
# written in C++ to make the drag-and-drop feel right.
# --------------------------------------------------------------------------


#: Files and ranks as the board widget indexes them: 0 is a1, 63 is h8.
def _square_name(index: int) -> str:
    import chess

    return chess.square_name(index)


def piece_set_json(request_json: str = "{}") -> str:
    """The piece drawings, one standalone SVG each.

    The native board asks for this once and caches the renderers. It exists so
    that a position on screen and the same position in the finished book are
    the *same drawing* — a separate on-screen piece set would mean an author
    choosing a diagram they had never actually seen.

    Request shape::

        {"light": "#ffffff", "dark": "#000000", "outline": "#000000"}
    """

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.render.pieces import PIECE_KEYS, SQUARE_SIZE, piece_shapes
        from sigil_chess.render.svg import _shape_svg

        request = json.loads(raw or "{}")
        light = request.get("light") or "#ffffff"
        dark = request.get("dark") or "#000000"
        outline = request.get("outline") or "#000000"

        drawings: dict[str, str] = {}
        for letter in PIECE_KEYS:
            for is_white in (True, False):
                fill = light if is_white else dark
                detail = outline if is_white else light
                body = "".join(
                    _shape_svg(shape, detail) for shape in piece_shapes(letter)
                )
                symbol = letter if is_white else letter.lower()
                drawings[symbol] = (
                    f'<svg xmlns="http://www.w3.org/2000/svg" '
                    f'viewBox="0 0 {SQUARE_SIZE:g} {SQUARE_SIZE:g}">'
                    f'<g fill="{fill}" stroke="{outline}" stroke-width="1.4" '
                    f'stroke-linejoin="round">{body}</g></svg>'
                )
        return {"square_size": SQUARE_SIZE, "pieces": drawings}

    return _guard(run, request_json)


def position_json(request_json: str) -> str:
    """Everything the board needs to draw and rule on one position.

    Request shape::

        {"fen": "...", "legal_moves": true}

    The piece map is keyed by square name rather than sent as a FEN, because
    the widget draws squares and would otherwise have to parse a FEN on every
    repaint. ``legal_moves`` is optional: a board in setup mode does not need
    them and a position mid-edit may not even be legal.
    """

    def run(raw: str) -> dict[str, Any]:
        import chess

        request = json.loads(raw)
        board, error = _board_from(request.get("fen") or "")
        if board is None:
            return {"ok": False, "error": error}

        pieces = {
            chess.square_name(square): piece.symbol()
            for square, piece in board.piece_map().items()
        }
        payload: dict[str, Any] = {
            "fen": board.fen(),
            "pieces": pieces,
            "turn": "w" if board.turn == chess.WHITE else "b",
            "castling": board.castling_xfen(),
            "fullmove": board.fullmove_number,
            "halfmove": board.halfmove_clock,
            "check": board.is_check(),
            "checkmate": board.is_checkmate(),
            "stalemate": board.is_stalemate(),
            "insufficient_material": board.is_insufficient_material(),
            "game_over": board.is_game_over(),
        }
        king = board.king(board.turn)
        payload["king_square"] = chess.square_name(king) if king is not None else ""
        if board.ep_square is not None:
            payload["en_passant"] = chess.square_name(board.ep_square)
        if request.get("legal_moves", True):
            payload["legal_moves"] = sorted(m.uci() for m in board.legal_moves)
        return payload

    return _guard(run, request_json)


def destinations_json(request_json: str) -> str:
    """Where a piece on one square may legally go.

    Request shape::

        {"fen": "...", "from": "e2"}

    This is what the widget highlights when a drag begins. ``promotions`` lists
    the destinations that would require choosing a piece, so the widget knows
    to raise the promotion chooser before committing rather than after.
    """

    def run(raw: str) -> dict[str, Any]:
        import chess

        request = json.loads(raw)
        board, error = _board_from(request.get("fen") or "")
        if board is None:
            return {"ok": False, "error": error}

        origin = request.get("from") or ""
        try:
            square = chess.parse_square(origin)
        except ValueError:
            return {"ok": False, "error": f"{origin!r} is not a square"}

        destinations, promotions = [], []
        for move in board.legal_moves:
            if move.from_square != square:
                continue
            name = chess.square_name(move.to_square)
            if name not in destinations:
                destinations.append(name)
            if move.promotion and name not in promotions:
                promotions.append(name)
        return {
            "from": origin,
            "destinations": sorted(destinations),
            "promotions": sorted(promotions),
        }

    return _guard(run, request_json)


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

    def run(raw: str) -> dict[str, Any]:
        import chess

        request = json.loads(raw)
        board, error = _board_from(request.get("fen") or "")
        if board is None:
            return {"ok": False, "error": error}

        uci = request.get("uci") or ""
        if not uci:
            origin, target = request.get("from") or "", request.get("to") or ""
            uci = f"{origin}{target}{request.get('promotion') or ''}"

        try:
            move = chess.Move.from_uci(uci)
        except ValueError:
            return {"legal": False, "reason": f"{uci!r} is not a move"}

        if move not in board.legal_moves:
            # A pawn reaching the last rank without a promotion piece is not
            # an illegal move, it is an incomplete one. Saying so lets the
            # widget put up the chooser instead of rejecting the drag.
            if _needs_promotion(board, move):
                return {
                    "legal": False,
                    "needs_promotion": True,
                    "from": chess.square_name(move.from_square),
                    "to": chess.square_name(move.to_square),
                    "choices": ["q", "r", "b", "n"],
                }
            return {"legal": False, "reason": "not a legal move in this position"}

        san = board.san(move)
        board.push(move)
        return {
            "legal": True,
            "san": san,
            "uci": move.uci(),
            "fen": board.fen(),
            "check": board.is_check(),
            "checkmate": board.is_checkmate(),
            "stalemate": board.is_stalemate(),
            "game_over": board.is_game_over(),
        }

    return _guard(run, request_json)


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

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core.fen import validate_fen

        request = json.loads(raw)
        fen = _fen_from_pieces(
            dict(request.get("pieces") or {}),
            turn=request.get("turn") or "w",
            castling=request.get("castling") or "-",
            en_passant=request.get("en_passant") or "-",
            halfmove=int(request.get("halfmove") or 0),
            fullmove=int(request.get("fullmove") or 1),
        )
        report = validate_fen(fen)
        return {"fen": fen, "report": report.to_dict()}

    return _guard(run, request_json)


def _board_from(fen: str):
    """A board from a FEN, or ``(None, reason)``.

    Accepts a placement-only FEN, which is what a board widget has while the
    user is arranging pieces.
    """
    import chess

    text = (fen or "").strip()
    if not text:
        return chess.Board(), ""
    try:
        return chess.Board(text), ""
    except ValueError:
        pass
    # Placement-only: fill in the fields a full FEN needs.
    try:
        return chess.Board(f"{text.split()[0]} w - - 0 1"), ""
    except (ValueError, IndexError) as exc:
        return None, f"unusable FEN: {exc}"


def _needs_promotion(board, move) -> bool:
    """True when *move* is a pawn reaching the last rank with no piece named."""
    import chess

    if move.promotion:
        return False
    piece = board.piece_at(move.from_square)
    if piece is None or piece.piece_type != chess.PAWN:
        return False
    last = 7 if piece.color == chess.WHITE else 0
    if chess.square_rank(move.to_square) != last:
        return False
    return any(
        candidate.from_square == move.from_square
        and candidate.to_square == move.to_square
        for candidate in board.legal_moves
    )


def _fen_from_pieces(
    pieces: dict[str, str],
    *,
    turn: str,
    castling: str,
    en_passant: str,
    halfmove: int,
    fullmove: int,
) -> str:
    """Assemble a FEN from a square-to-piece map."""
    import chess

    placement = []
    for rank in range(7, -1, -1):
        empty = 0
        row = ""
        for file_index in range(8):
            name = chess.square_name(chess.square(file_index, rank))
            symbol = pieces.get(name)
            if not symbol:
                empty += 1
                continue
            if empty:
                row += str(empty)
                empty = 0
            row += symbol
        if empty:
            row += str(empty)
        placement.append(row or "8")
    return " ".join(
        [
            "/".join(placement),
            turn if turn in ("w", "b") else "w",
            castling or "-",
            en_passant or "-",
            str(max(0, halfmove)),
            str(max(1, fullmove)),
        ]
    )


# --------------------------------------------------------------------------
# Book-level calls
# --------------------------------------------------------------------------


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

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core import edit
        from sigil_chess.core.game import Game

        request = json.loads(raw)
        game = Game.from_dict(request.get("game") or {})
        path = [int(p) for p in request.get("path") or []]
        operation = request.get("operation") or ""

        if operation == "promote":
            result = edit.promote_variation(game, path)
        elif operation == "demote":
            result = edit.demote_to_variation(game, path)
        elif operation == "delete_variation":
            result = edit.delete_variation(game, path)
        elif operation == "delete_from":
            result = edit.delete_from(game, path)
        elif operation == "comment":
            result = edit.set_comment(
                game, path, request.get("text") or "",
                before=bool(request.get("before")),
            )
        elif operation == "nags":
            result = edit.set_nags(game, path, list(request.get("nags") or []))
        else:
            return {"ok": False, "error": f"unknown operation {operation!r}"}

        return {"result": result.to_dict()}

    return _guard(run, request_json)


def game_to_pgn_json(request_json: str) -> str:
    """Write a serialized game back out as PGN text.

    Request shape::

        {"game": {...}, "wrap": 80}

    The other half of ``parse_pgn_json``. It exists so that an edit made to the
    game tree -- an annotation the engine suggested and a reviewer accepted --
    can be written back into the ``.pgn`` the author is editing, rather than
    living only in a panel until the window closes.
    """

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core.game import Game
        from sigil_chess.core.pgn import game_to_pgn

        request = json.loads(raw)
        game = Game.from_dict(request.get("game") or {})
        return {"pgn": game_to_pgn(game, wrap=int(request.get("wrap") or 80))}

    return _guard(run, request_json)


def classify_game_json(request_json: str) -> str:
    """Opening, ending and themes for one game.

    Request shape::

        {"game": {...serialized Game...}, "derive_themes": true}

    This is what the game-properties panel and the reports show, and it is one
    call rather than three because the caller wants all of it at once and each
    one replays the game.
    """

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core.eco import classify_game
        from sigil_chess.core.endgame import classify_endgame
        from sigil_chess.core.game import Game
        from sigil_chess.core.themes import collect_themes

        request = json.loads(raw)
        game = Game.from_dict(request.get("game") or {})
        derive = bool(request.get("derive_themes", True))
        opening = classify_game(game)
        return {
            "eco": opening.to_dict() if hasattr(opening, "to_dict") else
                   {"code": opening.code, "name": opening.name},
            "endgame": classify_endgame(game).to_dict(),
            "themes": [t.to_dict() for t in collect_themes(game, derive=derive)],
        }

    return _guard(run, request_json)


def build_book_json(request_json: str) -> str:
    """Build a whole book. Returns the file map, base64 for anything binary.

    Request shape::

        {"games": [...], "spec": {...}, "cache_path": "..."}

    This can run for minutes on a large book, so it must never be called from
    the UI thread — see the note on ``ChessRoutines``. ``cache_path`` opts into
    the incremental rebuild; without it every build is a full one.
    """

    def run(raw: str) -> dict[str, Any]:
        import base64

        from sigil_chess.core.game import Game
        from sigil_chess.layout.book import BookSpec, build
        from sigil_chess.layout.cache import BuildCache

        request = json.loads(raw)
        games = [Game.from_dict(g) for g in request.get("games") or []]
        spec = BookSpec.from_project(request.get("spec") or {})

        cache_path = request.get("cache_path") or ""
        cache = BuildCache.load(cache_path) if cache_path else None
        result = build(games, spec, cache=cache)
        if cache is not None and cache_path:
            cache.save(cache_path)

        files: dict[str, str] = {}
        binary: list[str] = []
        for href, data in result.files.items():
            try:
                files[href] = data.decode("utf-8")
            except UnicodeDecodeError:
                files[href] = base64.b64encode(data).decode("ascii")
                binary.append(href)

        return {
            "files": files,
            "binary": sorted(binary),
            "game_count": result.game_count,
            "chapter_count": result.chapter_count,
            "diagram_count": result.diagram_count,
            "unique_diagrams": result.unique_diagrams,
            "index_count": result.index_count,
            "embedded_fonts": result.embedded_fonts,
            "warnings": result.warnings,
            "cache_stats": result.cache_stats,
        }

    return _guard(run, request_json)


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

    def run(raw: str) -> dict[str, Any]:
        import base64 as b64

        from sigil_chess.layout.export import (
            count_sections,
            html_folder,
            printable_html,
            single_file_html,
        )

        request = json.loads(raw)
        files: dict[str, bytes] = {}
        for name, entry in (request.get("files") or {}).items():
            if "base64" in entry:
                files[name] = b64.b64decode(entry["base64"])
            else:
                files[name] = str(entry.get("text", "")).encode("utf-8")

        title = str(request.get("title") or "")
        language = str(request.get("language") or "en")

        if request.get("mode") == "printable":
            # For the PDF: images beside the document rather than inlined.
            # Measured: a 99-game book took over ten minutes to print from the
            # single-file version and eighteen seconds from this one.
            html, images = printable_html(files, title=title, language=language)
            return {
                "mode": "printable",
                "html": html,
                "sections": count_sections(files),
                "images": {
                    name: b64.b64encode(payload).decode("ascii")
                    for name, payload in images.items()
                },
            }

        if request.get("mode") == "folder":
            produced = html_folder(files, title=title, language=language)
            return {
                "mode": "folder",
                "sections": count_sections(files),
                "files": {
                    name: b64.b64encode(payload).decode("ascii")
                    for name, payload in produced.items()
                },
            }

        return {
            "mode": "single",
            "html": single_file_html(files, title=title, language=language),
            # Reported separately: an assembled book with nothing in it is a
            # valid document with a title and no content, and a caller that
            # only tests for an empty string would write that out.
            "sections": count_sections(files),
        }

    return _guard(run, request_json)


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

    def run(_: str) -> dict[str, Any]:
        from sigil_chess.core.san import PIECE_LETTERS
        from sigil_chess.layout.basic import DIAGRAM_MODES
        from sigil_chess.layout.book import BookSpec
        from sigil_chess.layout.indexes import INDEX_KINDS
        from sigil_chess.layout.templates import TEMPLATES
        from sigil_chess.render.fontprofile import available_profiles

        templates = [template.to_dict() for template in TEMPLATES.values()]

        try:
            profiles = sorted(available_profiles())
        except Exception:  # a missing profile dir is not fatal
            profiles = []

        return {
            "templates": templates,
            "indexes": list(INDEX_KINDS),
            "diagram_modes": list(DIAGRAM_MODES),
            "notation_languages": sorted(PIECE_LETTERS),
            "font_profiles": profiles,
            "chapter_modes": ["none", "header", "count"],
            "defaults": BookSpec().to_project(),
        }

    return _guard(run, request_json)


def tools_json(request_json: str = "{}") -> str:
    """List the shared user-facing ChessBook tools.

    The native UI and automation can discover the same tool names as the
    command-line and plugin callers without duplicating a catalog in C++.
    """

    def run(_: str) -> dict[str, Any]:
        from sigil_chess.tools import tool_catalog

        return {"tools": tool_catalog()}

    return _guard(run, request_json)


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

    def run(_: str) -> dict[str, Any]:
        from sigil_chess.render.fontprofile import (
            available_profiles,
            load_profile,
            user_profile_dir,
        )

        installed = _installed_font_families()
        user_dir = user_profile_dir()

        profiles = []
        for identifier, path in sorted(available_profiles().items()):
            entry: dict[str, Any] = {"id": identifier, "path": str(path)}
            try:
                profile = load_profile(identifier)
            except Exception as exc:
                # A broken profile is listed with its problem rather than
                # dropped: an invisible failure is what sends somebody looking
                # for a font that was never going to load.
                entry.update({"error": f"{type(exc).__name__}: {exc}"})
                profiles.append(entry)
                continue

            entry.update({
                "display_name": profile.display_name,
                "family": profile.family,
                "license": profile.license,
                "bundled": profile.bundled,
                "symbol_encoded": profile.symbol_encoded,
                "source_file": profile.source_file,
                "installed": profile.family.lower() in installed,
                "user": str(path).startswith(str(user_dir)),
            })
            profiles.append(entry)

        return {"profiles": profiles, "user_dir": str(user_dir)}

    return _guard(run, request_json)


def font_sample_json(request_json: str) -> str:
    """One position set in one chess font, as XHTML and CSS.

    Request shape::

        {"fen": "...", "profile": "chess-merida", "border": "thin"}

    The font manager shows this. It is the real renderer rather than a picture
    of one, so a profile whose square map is wrong looks wrong here -- which
    is the only place anyone would notice before the book was built.
    """

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core.fen import STARTING_FEN
        from sigil_chess.render.fontdiag import (
            FontDiagramOptions,
            css_for_profile,
            render_font_diagram,
        )

        request = json.loads(raw)
        options = FontDiagramOptions(
            profile=request.get("profile") or "chessmerida",
            border=request.get("border") or "thin",
            orientation=request.get("orientation") or "white",
        )
        result = render_font_diagram(request.get("fen") or STARTING_FEN, options)
        return {
            "xhtml": result.to_xhtml(),
            "css": css_for_profile(result.profile),
            "family": result.font_family,
            "alt_text": result.alt_text,
        }

    return _guard(run, request_json)


def _installed_font_families() -> set[str]:
    """Font families this machine has, lowercased. Empty if we cannot tell."""
    try:
        from fontTools.ttLib import TTFont
    except ImportError:
        return set()

    import os
    from pathlib import Path

    directories = [
        Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts",
        Path.home() / "AppData/Local/Microsoft/Windows/Fonts",
        Path("/usr/share/fonts"),
        Path("/usr/local/share/fonts"),
        Path.home() / ".fonts",
        Path.home() / ".local/share/fonts",
        Path("/Library/Fonts"),
        Path("/System/Library/Fonts"),
        Path.home() / "Library/Fonts",
    ]

    families: set[str] = set()
    for directory in directories:
        if not directory.is_dir():
            continue
        for path in list(directory.rglob("*.ttf")) + list(directory.rglob("*.otf")):
            try:
                font = TTFont(str(path), lazy=True, fontNumber=0)
                for record in font["name"].names:
                    if record.nameID == 1:
                        families.add(str(record).strip().lower())
                font.close()
            except Exception:  # one bad font is not a failure
                continue
    return families


def book_report_json(request_json: str) -> str:
    """Inventory the book's chess. @see :mod:`sigil_chess.report`

    Request shape::

        {"documents": [{"bookpath": "...", "text": "..."}],
         "stylesheets": [...],
         "files": [{"bookpath": "...", "bytes": 4211}]}

    ``files`` carries sizes because the size of a diagram is a property of the
    file and the document that uses it cannot say what it is.
    """

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.report import build_report

        request = json.loads(raw)
        report = build_report(
            request.get("documents") or [],
            files=request.get("files") or [],
            stylesheets=request.get("stylesheets") or [],
        )
        return report.to_dict()

    return _guard(run, request_json)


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

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.validate import validate_book

        request = json.loads(raw)
        report = validate_book(
            request.get("documents") or [],
            files=request.get("files") or [],
            stylesheets=request.get("stylesheets") or [],
            declared_licences=request.get("declared_licences") or [],
        )
        return report.to_dict()

    return _guard(run, request_json)


# --------------------------------------------------------------------------
# Reading diagrams out of pictures
# --------------------------------------------------------------------------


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

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.vision import detect_fen

        request = json.loads(raw)
        path = request.get("path") or ""
        if not path:
            return {"ok": False, "error": "no image was given to read"}

        source: Any = path
        offset_top = offset_left = 0
        region = request.get("region")
        if region:
            source, offset_top, offset_left = _cropped(path, region)

        detection = detect_fen(
            source,
            orientation=request.get("orientation") or "auto",
            caption=request.get("caption") or "",
        )
        if detection.board_box:
            # The caller draws the box on the whole image, not on the crop.
            top, left, height, width = detection.board_box
            detection.board_box = (top + offset_top, left + offset_left, height, width)
        return {"detection": detection.to_dict()}

    return _guard(run, request_json)


def _cropped(path: str, region: dict[str, Any]):
    """The part of *path* the caller drew a rectangle around.

    Returns ``(image, top, left)``: where the crop sits in the whole picture.
    """
    from PIL import Image

    from sigil_chess.vision.detect import on_white_paper

    with Image.open(path) as opened:
        image = on_white_paper(opened)
    left = max(0, int(region.get("left", 0)))
    top = max(0, int(region.get("top", 0)))
    right = min(image.width, left + int(region.get("width", image.width)))
    bottom = min(image.height, top + int(region.get("height", image.height)))
    if right - left < 32 or bottom - top < 32:
        return image, 0, 0
    return image.crop((left, top, right, bottom)), top, left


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

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.vision.batch import scan_images

        request = json.loads(raw)
        result = scan_images(
            request.get("images") or [],
            orientation=request.get("orientation") or "auto",
        )
        return {"scan": result.to_dict()}

    return _guard(run, request_json)


# --------------------------------------------------------------------------
# Engine — chessbook/IMPLEMENTATION_ROADMAP.md Phase 5
#
# Analysing a game is the one job in this program that is both slow and
# open-ended, so it is split into four calls rather than one: ask what work
# there is, do one unit of it, repeat, then judge the results. The interface
# drives that loop from its event loop, which is what makes the progress bar
# move and Cancel work — the same arrangement DiagramBatchDialog uses, for the
# same reason. See the note on ChessRoutines.
#
# The engine process itself is *not* restarted between steps. It is the one
# piece of state this module keeps; engine_close_json disposes of it.
# --------------------------------------------------------------------------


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

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.engine import discovery

        request = json.loads(raw or "{}")
        if request.get("rescan"):
            discovery.clear_cache()

        engines = discovery.find_engines(
            str(request.get("path") or ""),
            [str(a) for a in request.get("args") or []],
            probe_all=bool(request.get("probe_all", True)),
        )
        usable = [entry for entry in engines if entry.ok]
        return {
            "available": bool(usable),
            "selected": usable[0].to_dict() if usable else None,
            "engines": [entry.to_dict() for entry in engines],
            "user_dir": str(discovery.user_engine_dir()),
        }

    return _guard(run, request_json)


def engine_analyse_json(request_json: str) -> str:
    """Evaluate one position.

    Request shape::

        {"fen": "...", "options": {"path": "...", "threads": 2, "hash_mb": 128},
         "limit": {"movetime_ms": 500, "depth": 0}, "multipv": 3}

    This is what the evaluation bar in the chess pane calls, once per position
    the author looks at. It blocks for ``movetime_ms``, so the caller keeps
    that short and asks again rather than asking for a long search.
    """

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.engine import uci

        request = json.loads(raw)
        options = uci.Options.from_dict(request.get("options"))
        limit = uci.Limit.from_dict(request.get("limit"))
        multipv = request.get("multipv")
        session = uci.session(options)
        analysis = session.analyse(
            str(request.get("fen") or ""),
            limit,
            multipv=None if multipv is None else int(multipv),
        )
        return {"analysis": analysis, "engine": session.identity}

    return _guard(run, request_json)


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

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core.game import Game
        from sigil_chess.engine.analysis import plan_game

        request = json.loads(raw)
        plan = plan_game(
            Game.from_dict(request.get("game") or {}),
            include_variations=bool(request.get("include_variations", True)),
            max_depth=int(request.get("max_depth", 2)),
            max_moves=int(request.get("max_moves", 0)),
        )
        return {"plan": plan.to_dict()}

    return _guard(run, request_json)


def engine_step_json(request_json: str) -> str:
    """Analyse one position from a plan. One turn of the interface's loop.

    Request shape: the same as :func:`engine_analyse_json`. It is a separate
    entry point because it means something different — one unit of a job the
    caller is driving — and because a future version can cache across steps
    here without changing what the evaluation bar does.
    """
    return engine_analyse_json(request_json)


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

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core.game import Game
        from sigil_chess.engine.analysis import Plan, Thresholds, review

        request = json.loads(raw)
        result = review(
            Game.from_dict(request.get("game") or {}),
            Plan.from_dict(request.get("plan") or {}),
            dict(request.get("evaluations") or {}),
            Thresholds.from_dict(request.get("thresholds")),
            max_diagrams=int(request.get("max_diagrams", 8)),
        )
        return {"review": result.to_dict()}

    return _guard(run, request_json)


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

    def run(raw: str) -> dict[str, Any]:
        from sigil_chess.core.game import Game
        from sigil_chess.engine import uci
        from sigil_chess.engine.analysis import Thresholds, plan_game, review

        request = json.loads(raw)
        game = Game.from_dict(request.get("game") or {})
        plan = plan_game(
            game,
            include_variations=bool(request.get("include_variations", True)),
            max_depth=int(request.get("max_depth", 2)),
            max_moves=int(request.get("max_moves", 0)),
        )

        options = uci.Options.from_dict(request.get("options"))
        limit = uci.Limit.from_dict(request.get("limit"))
        multipv = request.get("multipv")
        borrowed = uci.session_is_open(options)
        session = uci.session(options)

        evaluations: dict[str, Any] = {}
        failed = ""
        try:
            for fen in plan.positions:
                analysis = session.analyse(
                    fen, limit, multipv=None if multipv is None else int(multipv)
                )
                evaluations[fen] = analysis
                if not analysis.get("ok"):
                    # One dead engine, not one dead position: stop rather than
                    # spend a minute collecting the same failure eighty times.
                    failed = str(analysis.get("error") or "")
                    break
        finally:
            if not borrowed:
                uci.close_session()

        result = review(
            game, plan, evaluations,
            Thresholds.from_dict(request.get("thresholds")),
            max_diagrams=int(request.get("max_diagrams", 8)),
        )
        return {
            "review": result.to_dict(),
            "engine": session.identity,
            "analysed": len(evaluations),
            "planned": len(plan.positions),
            "engine_error": failed,
        }

    return _guard(run, request_json)


def engine_close_json(request_json: str = "{}") -> str:
    """Shut the engine process down. Safe when there is none running."""

    def run(_raw: str) -> dict[str, Any]:
        from sigil_chess.engine import uci

        uci.close_session()
        return {"closed": True}

    return _guard(run, request_json)


if __name__ == "__main__":  # pragma: no cover - manual smoke test
    print(diagnostics())
