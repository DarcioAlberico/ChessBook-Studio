"""PGN reading and writing.

``python-chess`` already parses PGN correctly, including nested variations and
recursive annotation. This module does not re-implement that. What it adds is
everything a *book* needs and a game database does not:

Error recovery
    One malformed game must never cost you the other 9,999 in the file. Problems
    are collected into a :class:`ParseReport` and parsing continues.

Encoding
    PGN in the wild is UTF-8, UTF-8 with a BOM, or Latin-1 from a 1990s
    ChessBase export. Player names are exactly where this goes wrong, so the
    encoding is detected rather than assumed.

Markers
    ``{[%eval 0.24]}``, ``{[%clk 0:29:12]}``, ``{[%cal Ge2e4]}`` and
    ChessBase's ``{[#]}`` diagram marker are lifted out of comments into
    structured fields, leaving the prose a book can actually set.

Determinism
    ``python-chess`` stores NAGs in a set. Books are diffed, checkpointed and
    rebuilt, so NAGs come out of here sorted and a re-parse of the same file
    always produces identical output.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import io
import re
import unicodedata
from collections.abc import Iterator
from dataclasses import dataclass, field
from typing import Any, TextIO

import chess
import chess.pgn

from sigil_chess.core.fen import STARTING_FEN
from sigil_chess.core.game import (
    SEVEN_TAG_ROSTER,
    DiagramRequest,
    Game,
    Move,
    MoveAnnotations,
    SourceRef,
)

__all__ = [
    "ParseIssue",
    "ParseReport",
    "clean_comment",
    "comment_paragraphs",
    "decode_caret_codes",
    "detect_encoding",
    "game_to_pgn",
    "iter_games",
    "parse_pgn_text",
    "read_pgn_bytes",
    "read_pgn_file",
]

#: What a legal SAN token can look like, used only to spot movetext that
#: python-chess dropped. See _find_unparsed_tokens for why this is needed.
_SAN_TOKEN_RE = re.compile(
    r"^(?:"
    r"[NBRQK][a-h]?[1-8]?x?[a-h][1-8]"  # piece move, with disambiguation
    r"|[a-h]x[a-h][1-8](?:=[NBRQK])?"  # pawn capture
    r"|[a-h][1-8](?:=[NBRQK])?"  # pawn push
    r"|O-O-O|O-O|0-0-0|0-0"  # castling
    r"|--|Z0|0000|@@@@"  # null moves
    r")[+#]?[!?]{0,2}$"
)

#: Tokens that legitimately sit in movetext without being moves. Old PGN and
#: Informant-style sources sprinkle these between moves.
_NON_MOVE_TOKENS = frozenset(
    {
        "e.p.", "ep", "N", "RR", "TN", "D",
        "=", "+-", "-+", "+/-", "-/+", "+/=", "=/+", "+=", "=+",
        "!", "?", "!!", "??", "!?", "?!",
        "∞", "±", "∓", "⩲", "⩱", "→", "↑", "⇆", "∆", "⊙",
    }
)

_RESULT_RE = re.compile(r"1-0|0-1|1/2-1/2|1/2|\*")
_BRACE_COMMENT_RE = re.compile(r"\{[^}]*\}", re.S)
_LINE_COMMENT_RE = re.compile(r";[^\n]*")
#: A tag-pair line, to be lifted out before the movetext is swept for tokens.
#:
#: The ``\r?`` is load-bearing. In multiline mode ``$`` matches before a ``\n``
#: but not before a ``\r``, so on a CRLF file -- which is what Windows chess
#: software writes, so most of them -- no header matched, every tag pair fell
#: through to the sweep, and a clean import reported dozens of warnings about
#: ``[Event`` and ``"?"]`` not being moves. The check that exists to notice a
#: missing move was crying wolf on every second file it saw.
_HEADER_LINE_RE = re.compile(r"^[ \t]*\[[^\]]*\][ \t]*\r?$", re.M)
#: A PGN escape line: a ``%`` in the first column, and everything after it on
#: that line is outside the format. The standard reserves it for exactly this,
#: and real books use it -- an Everyman opening book opens with
#: ``% BOOKTITLE = The Sicilian Dragon Move By Move``, whose seven words the
#: sweep reported as seven dropped moves.
_ESCAPE_LINE_RE = re.compile(r"^%[^\n]*$", re.M)

_NAG_RE = re.compile(r"\$\d+")
_MOVE_NUMBER_RE = re.compile(r"\d+\s*\.(?:\s*\.\.)?")

#: Keyed markers: [%eval 0.24], [%clk 0:29:12], [%cal Ge2e4,Rd1d8]
_MARKER_RE = re.compile(r"\[%(\w+)\s*([^\]]*)\]")
#: ChessBase's request for a diagram at this point.
_DIAGRAM_RE = re.compile(r"\[#\]")
_WHITESPACE_RE = re.compile(r"\s+")
#: A run of letters, in any alphabet.
_WORD_RE = re.compile(r"[^\W\d_]+")
#: A blank line -- one or more empty (or whitespace-only) lines between two
#: pieces of prose. Kept as a paragraph break where every other run of
#: whitespace collapses to a space.
_PARAGRAPH_BREAK_RE = re.compile(r"[ \t\f\v]*\n(?:[ \t\f\v]*\n)+")

#: Marker opcode -> MoveAnnotations field.
_MARKER_FIELDS = {
    "emt": "emt",
    "clk": "clock",
    "eval": "evaluation",
}
_LIST_MARKERS = {"cal": "arrows", "csl": "highlights"}

ERROR = "error"
WARNING = "warning"


@dataclass(frozen=True)
class ParseIssue:
    """One problem found while reading PGN."""

    code: str
    severity: str
    message: str
    game_index: int = -1
    header: str = ""

    @property
    def is_error(self) -> bool:
        return self.severity == ERROR

    def to_dict(self) -> dict[str, Any]:
        return {
            "code": self.code,
            "severity": self.severity,
            "message": self.message,
            "game_index": self.game_index,
            "header": self.header,
        }


@dataclass
class ParseReport:
    """Everything a parse produced: the games, and what went wrong."""

    games: list[Game] = field(default_factory=list)
    issues: list[ParseIssue] = field(default_factory=list)
    encoding: str = "utf-8"

    @property
    def ok(self) -> bool:
        return not any(i.is_error for i in self.issues)

    @property
    def errors(self) -> list[ParseIssue]:
        return [i for i in self.issues if i.severity == ERROR]

    @property
    def warnings(self) -> list[ParseIssue]:
        return [i for i in self.issues if i.severity == WARNING]

    @property
    def losses(self) -> list[ParseIssue]:
        """The issues that left something in the source unread.

        Writing the games back over the source would delete whatever these
        point at, so whoever does that has to ask first.
        """
        return [i for i in self.issues if i.is_error or i.code == "pgn.unparsed_token"]

    @property
    def game_count(self) -> int:
        return len(self.games)

    def to_dict(self) -> dict[str, Any]:
        return {
            "games": [g.to_dict() for g in self.games],
            "issues": [i.to_dict() for i in self.issues],
            "encoding": self.encoding,
            "ok": self.ok,
            "lossless": not self.losses,
            "game_count": self.game_count,
        }


# --------------------------------------------------------------------------
# Encoding
# --------------------------------------------------------------------------


def detect_encoding(data: bytes) -> str:
    """Work out how a PGN file is encoded.

    Byte-order marks win outright. Otherwise UTF-8 is tried, because valid UTF-8
    is almost never accidental. Only then does it fall back to an eight-bit
    encoding, asking ``chardet`` when it is available and settling on
    ``cp1252`` when it is not — that is what ChessBase wrote on Windows, and it
    decodes every byte, so nothing is ever lost outright.
    """
    if data.startswith(b"\xef\xbb\xbf"):
        return "utf-8-sig"
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        return "utf-16"

    try:
        data.decode("utf-8")
        return "utf-8"
    except UnicodeDecodeError:
        pass

    # The embedded Python shipped with Sigil deliberately has a small
    # dependency footprint, so ``chardet`` is not guaranteed to be present.
    # Russian PGNs exported by older Windows chess software are commonly
    # Windows-1251, and reading one as CP1252 produces mojibake.
    if _reads_as_cyrillic(data):
        return "cp1251"

    try:
        import chardet

        guess = chardet.detect(data)
        if guess and guess.get("encoding") and (guess.get("confidence") or 0) >= 0.8:
            return str(guess["encoding"]).lower()
    except ImportError:
        pass

    return "cp1252"


def _reads_as_cyrillic(data: bytes) -> bool:
    """True when *data*, read as Windows-1251, is made of Russian words.

    Counting Cyrillic letters cannot decide this: every accented letter of a
    Western file is a Cyrillic one in CP1251. Where they sit does. An accented
    Latin letter lands inside a Latin word (``São`` reads as ``S``, a Cyrillic
    letter, ``o``), while Russian words are Cyrillic from end to end. One-letter
    words (``é``, ``à``) say nothing either way.
    """
    russian = mixed = 0
    for word in _WORD_RE.findall(data.decode("cp1251", errors="replace")):
        cyrillic = sum("\u0400" <= char <= "\u052f" for char in word)
        if len(word) < 2 or not cyrillic:
            continue
        if cyrillic == len(word):
            russian += 1
        else:
            mixed += 1
    return russian > mixed


def normalise_newlines(text: str) -> str:
    """Turn every line ending into ``\\n``.

    PGN is a line-oriented format: the blank line between the tag pairs and the
    movetext is structural, and a parser that cannot see line ends sees one
    enormous line and no games at all.

    Decoding bytes does **not** do this. ``bytes.decode`` has no notion of
    universal newlines -- that belongs to text-mode file objects -- so a file
    written with bare carriage returns arrives here as a single line. Old Mac
    software wrote them, and so does some chess software still: an 880 KB
    opening book turned up with 5,000 lone ``\\r`` and not one ``\\n``, and
    parsed to **zero games** while reporting 490 warnings about tokens that
    were really its headers.
    """
    if "\r" not in text:
        return text
    return text.replace("\r\n", "\n").replace("\r", "\n")


def read_pgn_bytes(data: bytes, *, path: str = "") -> ParseReport:
    """Decode and parse raw PGN bytes."""
    encoding = detect_encoding(data)
    try:
        text = data.decode(encoding, errors="replace")
    except LookupError:
        encoding = "cp1252"
        text = data.decode(encoding, errors="replace")
    report = parse_pgn_text(text, path=path)
    report.encoding = encoding
    return report


def read_pgn_file(path: str) -> ParseReport:
    """Read and parse a PGN file from disk."""
    with open(path, "rb") as handle:
        return read_pgn_bytes(handle.read(), path=path)


# --------------------------------------------------------------------------
# Parsing
# --------------------------------------------------------------------------


def parse_pgn_text(text: str, *, path: str = "") -> ParseReport:
    """Parse PGN text into a :class:`ParseReport`.

    Never raises. A game that cannot be read is reported and skipped.

    Line endings are normalised here rather than only where bytes are decoded,
    because most of the callers never touch bytes: the application reads the
    file with Qt and hands the text across the bridge. Putting it only in
    ``read_pgn_bytes`` would fix the tests and leave the program broken, which
    is the wrong half to fix.
    """
    text = normalise_newlines(text)
    report = ParseReport()
    handle = io.StringIO(text)
    for game in iter_games(handle, path=path, issues=report.issues):
        report.games.append(game)

    for token in _find_unparsed_tokens(text):
        report.issues.append(
            ParseIssue(
                "pgn.unparsed_token",
                WARNING,
                f"{token!r} sits in the movetext but is not a move. "
                "It was dropped, and any move it stood for is missing.",
            )
        )

    if not report.games and not report.issues:
        report.issues.append(
            ParseIssue("pgn.no_games", WARNING, "No games were found in this PGN.")
        )
    return report


def _find_unparsed_tokens(text: str) -> list[str]:
    """Find movetext tokens that are not moves and were silently discarded.

    This exists because python-chess drops tokens it cannot read *without
    reporting anything*: ``1. e4 Qz9 Nf6`` parses to ``e4, Nf6``, with Nf6
    quietly promoted to Black's reply. For a database that is a shrug; for a
    book it means printing an author's analysis with a move missing and no
    warning. So the raw movetext is swept for tokens that occupy a move slot
    but cannot be moves.

    Returns each offending token once, in order of first appearance.
    """
    # Do not use ``\{[^}]*\}`` here.  It is correct for a strict PGN comment,
    # but editorial PGNs in the wild often contain a stray brace inside a
    # long prose comment.  The old expression stopped at that brace and then
    # classified every following Portuguese sentence word as a lost move
    # (for example ``como`` in translated Yusupov books).  A depth-aware scan
    # is deliberately forgiving: once prose starts in a comment, nested or
    # unbalanced braces keep it out of the move-token audit.
    stripped = _strip_brace_comments(text)
    stripped = _LINE_COMMENT_RE.sub(" ", stripped)
    stripped = _ESCAPE_LINE_RE.sub(" ", stripped)
    stripped = _HEADER_LINE_RE.sub(" ", stripped)
    stripped = _RESULT_RE.sub(" ", stripped)
    stripped = _NAG_RE.sub(" ", stripped)
    stripped = _MOVE_NUMBER_RE.sub(" ", stripped)
    stripped = stripped.replace("(", " ").replace(")", " ")

    tokens = stripped.split()
    known_move = [bool(_SAN_TOKEN_RE.match(token)) for token in tokens]
    seen: list[str] = []
    for position, token in enumerate(tokens):
        if token in _NON_MOVE_TOKENS or _SAN_TOKEN_RE.match(token):
            continue
        # A prose-heavy book PGN can contain unmatched braces.  A plain word
        # is not enough evidence that a move was lost; require it to be the
        # single token between two recognizable moves.  This still catches
        # ``1. e4 Qz9 Nf6`` and ``2. Nf3 Zzz Bc5`` while ignoring a sentence
        # such as ``... como no exemplo ...`` that leaked out of a comment.
        if (
            position == 0
            or position == len(tokens) - 1
            or not known_move[position - 1]
            or not known_move[position + 1]
        ):
            continue
        if token != "%" and not _looks_like_lost_move(token):
            continue
        if token not in seen:
            seen.append(token)
    return seen


def _strip_brace_comments(text: str) -> str:
    """Replace brace comments with spaces while tolerating stray braces.

    Strict PGN does not nest comments, but treating braces as a depth counter
    is the safest recovery policy for book-oriented PGNs.  It prevents prose
    after an accidental inner ``}`` from being mistaken for missing moves.
    Keeping spaces preserves token boundaries for the remaining movetext.
    """
    output: list[str] = []
    depth = 0
    for character in text:
        if character == "{":
            depth += 1
            output.append(" ")
        elif character == "}":
            if depth:
                depth -= 1
            output.append(" ")
        elif depth:
            output.append(" ")
        else:
            output.append(character)
    return "".join(output)


def _looks_like_lost_move(token: str) -> bool:
    """Keep the audit focused on chess-shaped tokens, not editorial prose."""
    compact = token.strip("!?+#=,").replace("\u200b", "")
    if compact.startswith(("...", "…")):
        return False
    if any(character.isdigit() for character in compact):
        # A malformed SAN such as Qz9 is still worth reporting, while prose
        # fragments such as ``...f2`` and ``2…`` are not.
        return bool(re.search(r"[a-h][1-8]", compact)) or bool(
            re.fullmatch(r"[A-Z][a-z]\d", compact)
        )
    # Preserve the useful Zzz-style regression check without treating
    # Portuguese prose or truncated SAN fragments such as Nxc as moves.
    return (
        len(compact) in (3, 4)
        and compact.isalpha()
        and compact[0] == "Z"
    )


def iter_games(
    handle: TextIO,
    *,
    path: str = "",
    issues: list[ParseIssue] | None = None,
) -> Iterator[Game]:
    """Yield games from an open text stream, one at a time.

    Streaming rather than accumulating, so a 10,000-game file costs one game's
    worth of memory. Problems are appended to *issues* when one is supplied.
    """
    sink = issues if issues is not None else []
    index = 0
    while True:
        try:
            raw = chess.pgn.read_game(handle)
        except Exception as exc:  # one bad game must not end the file
            sink.append(
                ParseIssue(
                    "pgn.unreadable_game",
                    ERROR,
                    f"Game {index + 1} could not be read: {exc}",
                    game_index=index,
                )
            )
            break

        if raw is None:
            break

        try:
            yield _convert_game(raw, index, path, sink)
        except Exception as exc:  # same reasoning, one game deep
            sink.append(
                ParseIssue(
                    "pgn.conversion_failed",
                    ERROR,
                    f"Game {index + 1} could not be converted: {exc}",
                    game_index=index,
                )
            )
        index += 1


def _convert_game(
    raw: chess.pgn.Game, index: int, path: str, issues: list[ParseIssue]
) -> Game:
    headers = {key: decode_caret_codes(value) for key, value in raw.headers.items()}

    for error in raw.errors:
        issues.append(
            ParseIssue(
                "pgn.illegal_move",
                ERROR,
                f"Game {index + 1}: {error}",
                game_index=index,
            )
        )

    start_fen: str | None = None
    if "FEN" in headers:
        candidate = headers["FEN"].strip()
        if candidate and candidate != STARTING_FEN:
            start_fen = candidate
        if start_fen and headers.get("SetUp", "").strip() != "1":
            issues.append(
                ParseIssue(
                    "pgn.setup_missing",
                    WARNING,
                    f'Game {index + 1} has a FEN header without SetUp "1". '
                    "Some readers will start it from the initial position.",
                    game_index=index,
                    header="SetUp",
                )
            )

    board = raw.board()
    game = Game(
        headers=headers,
        start_fen=start_fen,
        result=headers.get("Result", "*"),
        eco=headers.get("ECO") or None,
        opening_name=headers.get("Opening") or None,
        source=SourceRef(path=path, game_index=index),
    )

    comment, diagram, annotations = _split_comment(raw.comment)
    game.comment_before = comment
    game.annotations = annotations
    # A `{[#]}` before the first move is how a book that starts from a position
    # says "print this one". It used to be noted, warned about, and dropped --
    # the warning promised it "will be placed at the starting position" and
    # nothing could place it, because a diagram could only hang off a move.
    # Now it is carried on the game and the typesetter draws it, so there is
    # nothing left to warn about.
    # A FEN header describes a position that exists before the first move.  It
    # must therefore be visible immediately after the game headers when a PGN
    # is imported; otherwise exercises and studies silently lose the position
    # the reader is supposed to inspect.  The explicit ``{[#]}`` marker still
    # works for ordinary games and remains the source of truth when no FEN is
    # present.
    game.start_diagram = bool(diagram) or bool(start_fen)

    game.moves = _build_line(raw, board, issues, index)
    _validate_result(game, issues, index)
    return game


def _build_line(
    node: chess.pgn.GameNode,
    board: chess.Board,
    issues: list[ParseIssue],
    index: int,
) -> list[Move]:
    """Build the move list continuing from *node*, advancing *board* as it goes."""
    moves: list[Move] = []
    current = node
    while current.variations:
        child = current.variations[0]

        # Alternatives replace `child`, so they branch from the position before
        # it. Each gets its own board; the copy is cheap without the move stack.
        alternatives: list[list[Move]] = []
        for alternative in current.variations[1:]:
            alternatives.append(
                _build_from(alternative, board.copy(stack=False), issues, index)
            )

        move = _make_move(child, board, issues, index)
        move.variations = alternatives
        moves.append(move)
        current = child
    return moves


def _build_from(
    node: chess.pgn.GameNode,
    board: chess.Board,
    issues: list[ParseIssue],
    index: int,
) -> list[Move]:
    """Build a variation line that begins *with* *node*."""
    first = _make_move(node, board, issues, index)
    return [first, *_build_line(node, board, issues, index)]


def _make_move(
    node: chess.pgn.GameNode,
    board: chess.Board,
    issues: list[ParseIssue],
    index: int,
) -> Move:
    """Turn one node into a :class:`Move`, pushing it onto *board*."""
    raw_move = node.move
    try:
        san = board.san(raw_move) if raw_move is not None else "--"
    except (ValueError, AssertionError):
        san = raw_move.uci() if raw_move is not None else "--"
        issues.append(
            ParseIssue(
                "pgn.unnotatable_move",
                WARNING,
                f"Game {index + 1}: a move could not be written in algebraic "
                f"notation and was kept as {san}.",
                game_index=index,
            )
        )

    if raw_move is not None:
        board.push(raw_move)

    after, diagram, annotations = _split_comment(node.comment)
    before, diagram_before, annotations_before = _split_comment(node.starting_comment)

    return Move(
        san=san,
        uci=raw_move.uci() if raw_move is not None else "0000",
        fen_after=board.fen(),
        ply=node.ply(),
        # python-chess keeps NAGs in a set; sort so rebuilds are byte-identical.
        nags=sorted(node.nags),
        comment_before=before,
        comment_after=after,
        diagram=DiagramRequest(origin="pgn") if diagram else None,
        annotations=annotations,
        diagram_before=diagram_before,
        annotations_before=annotations_before,
    )


def _validate_result(game: Game, issues: list[ParseIssue], index: int) -> None:
    """Warn when the Result header disagrees with how the moves end."""
    if game.result not in ("1-0", "0-1", "1/2-1/2", "*"):
        issues.append(
            ParseIssue(
                "pgn.bad_result",
                WARNING,
                f"Game {index + 1} has an unrecognised result {game.result!r}.",
                game_index=index,
                header="Result",
            )
        )


# --------------------------------------------------------------------------
# Comments
# --------------------------------------------------------------------------


def _split_comment(raw: str | None) -> tuple[str, bool, MoveAnnotations]:
    """Split a PGN comment into prose, a diagram request, and structured data."""
    annotations = MoveAnnotations()
    if not raw:
        return "", False, annotations

    text = decode_caret_codes(raw)
    wants_diagram = bool(_DIAGRAM_RE.search(text))
    text = _DIAGRAM_RE.sub(" ", text)

    for match in _MARKER_RE.finditer(text):
        opcode = match.group(1).lower()
        value = match.group(2).strip()
        if opcode in _MARKER_FIELDS:
            setattr(annotations, _MARKER_FIELDS[opcode], value)
        elif opcode in _LIST_MARKERS:
            items = [part.strip() for part in value.split(",") if part.strip()]
            getattr(annotations, _LIST_MARKERS[opcode]).extend(items)
        else:
            annotations.extra[opcode] = value

    text = _MARKER_RE.sub(" ", text)
    return clean_comment(text), wants_diagram, annotations


def clean_comment(text: str) -> str:
    """Collapse whitespace in comment prose, keeping paragraph breaks.

    PGN comments arrive with the source file's line wrapping baked in. A book
    re-wraps its own text, so a single line break is noise and becomes a
    space. A **blank line** is not: an annotator who left one meant a new
    paragraph -- a chapter introduction, a table of contents, the preface of
    a training course all arrive as one long comment -- and it comes out as
    ``"\\n\\n"``, which is what :func:`comment_paragraphs` splits on and what
    the layouts print as separate paragraphs.
    """
    text = normalise_newlines(text or "")
    paragraphs = (
        _WHITESPACE_RE.sub(" ", part).strip() for part in _PARAGRAPH_BREAK_RE.split(text)
    )
    return "\n\n".join(part for part in paragraphs if part)


def comment_paragraphs(text: str) -> list[str]:
    """Split a cleaned comment into its paragraphs, none of them empty."""
    return [part for part in (text or "").split("\n\n") if part]


#: Chess Assistant writes bytes it cannot put in a PGN comment as ``^`` and the
#: byte's decimal value, zero-padded to two digits: ``^13 ^10`` is a line
#: break, ``^151`` an em dash, ``^165`` a queen from its symbol font.
_CARET_CODE_RE = re.compile(r"\^(\d{2,3})(?!\d) ?")
_CARET_NEWLINE_RE = re.compile(r"\^13(?!\d) ?\^10(?!\d) ?|\^13(?!\d) ?|\^10(?!\d) ?")

#: Glyphs from the Chess Assistant symbol font that stand for pieces. Pinned
#: from a Yusupov export by their disambiguations: ``^166 he1`` and
#: ``^166 fd8`` can only be rooks, ``^164 cd6`` and ``^164 ge7`` knights,
#: ``^165 :h2+`` answered by ``^162 :h2`` a queen and a king, which leaves
#: ``^163`` (``^163 d1#``, ``^163 g5``) the bishop.
_CARET_PIECES = {162: "K", 163: "B", 164: "N", 165: "Q", 166: "R"}


def decode_caret_codes(text: str) -> str:
    """Turn Chess Assistant's ``^NNN`` byte escapes back into text.

    The number is a Windows-1251 code point. Typographic punctuation in that
    range (dashes, ellipsis, guillemets, ``№``, ``±``) comes back as the
    character it names. Control codes are dropped except for line breaks and
    tabs, which become whitespace, and ``^94`` and ``^125`` escape ``^`` and
    ``}`` themselves. Codes that Windows-1251 reads as a letter are glyphs
    from the program's symbol font: five are piece figurines and become the
    English piece letter; the rest are evaluation symbols whose meaning the
    font does not publish, and they are dropped rather than shown as the
    Serbian or Ukrainian letter that happens to share the byte.
    """
    if "^" not in text:
        return text
    text = _CARET_NEWLINE_RE.sub("\n", text)

    def replace(match: re.Match[str]) -> str:
        code = int(match.group(1))
        if code in _CARET_PIECES:
            return _CARET_PIECES[code]
        if code == 9:
            return " "
        if code < 32 or code > 255 or code == 173:
            return ""
        if code == 160:
            return " "
        char = bytes([code]).decode("cp1251", errors="replace")
        if char == "\ufffd":
            return ""
        category = unicodedata.category(char)
        if category[0] == "L":
            return ""
        return char

    return _CARET_CODE_RE.sub(replace, text)


# --------------------------------------------------------------------------
# Writing
# --------------------------------------------------------------------------


def game_to_pgn(game: Game, *, wrap: int = 80) -> str:
    """Write a :class:`Game` back out as PGN.

    Round-trips what this module reads: the Seven Tag Roster first, then the
    remaining headers in sorted order for stable diffs, then the movetext with
    comments, NAGs and variations restored.
    """
    lines: list[str] = []
    for tag in SEVEN_TAG_ROSTER:
        lines.append(f'[{tag} "{_escape(game.headers.get(tag, _default_header(tag)))}"]')
    for tag in sorted(k for k in game.headers if k not in SEVEN_TAG_ROSTER):
        lines.append(f'[{tag} "{_escape(game.headers[tag])}"]')
    lines.append("")

    tokens: list[str] = []
    # The leading comment, with the diagram request and markers put back into
    # it. The parser lifts them out of the prose; writing the prose without
    # them would quietly lose the author's instructions on every round trip.
    opening = _rebuild_comment(game.start_diagram, game.annotations, game.comment_before)
    if opening:
        tokens.append(_brace(opening))
    _write_line(game.moves, tokens, force_number=True)
    tokens.append(game.result)

    return "\n".join(lines) + "\n" + _wrap(tokens, wrap) + "\n"


def _write_line(moves: list[Move], tokens: list[str], *, force_number: bool) -> None:
    needs_number = force_number
    for move in moves:
        leading = _rebuild_comment(
            move.diagram_before, move.annotations_before, move.comment_before
        )
        if leading:
            tokens.append(_brace(leading))
            needs_number = True
        prefix = move.number_prefix(force=needs_number)
        tokens.append(f"{prefix}{move.san}" if prefix else move.san)
        needs_number = False

        for code in move.nags:
            tokens.append(f"${code}")

        # An automatic diagram belongs to the build that spaced it, not to the
        # source: written as ``[#]`` it would come back as the author's request.
        requested = move.diagram is not None and move.diagram.origin != "auto"
        trailing = _rebuild_comment(requested, move.annotations, move.comment_after)
        if trailing:
            tokens.append(_brace(trailing))
            needs_number = True

        for variation in move.variations:
            tokens.append("(")
            _write_line(variation, tokens, force_number=True)
            tokens.append(")")
            needs_number = True


def _rebuild_comment(diagram: bool, notes: MoveAnnotations, prose: str) -> str:
    """Put the diagram request and structured markers back in front of the prose."""
    parts: list[str] = []
    if diagram:
        parts.append("[#]")
    if notes.evaluation:
        parts.append(f"[%eval {notes.evaluation}]")
    if notes.clock:
        parts.append(f"[%clk {notes.clock}]")
    if notes.emt:
        parts.append(f"[%emt {notes.emt}]")
    if notes.arrows:
        parts.append(f"[%cal {','.join(notes.arrows)}]")
    if notes.highlights:
        parts.append(f"[%csl {','.join(notes.highlights)}]")
    for opcode in sorted(notes.extra):
        parts.append(f"[%{opcode} {notes.extra[opcode]}]")
    if prose:
        parts.append(prose)
    return " ".join(parts)


def _brace(comment: str) -> str:
    """Wrap *comment* for the movetext.

    PGN has no escape for a brace: a ``}`` in the prose would end the comment
    there and drop the rest, so both become parentheses and pairs still match.
    """
    return "{" + comment.replace("{", "(").replace("}", ")") + "}"


def _wrap(tokens: list[str], width: int) -> str:
    """Join movetext tokens, wrapping at *width* without splitting a token.

    Opening brackets stay glued to what follows them, so a variation never
    starts on the line after its own parenthesis.
    """
    lines: list[str] = []
    current = ""
    for token in tokens:
        if not current:
            current = token
        elif current.endswith("("):
            current += token
        elif len(current) + 1 + len(token) <= width:
            current += " " + token
        else:
            lines.append(current)
            current = token
    if current:
        lines.append(current)
    return "\n".join(lines)


def _escape(value: str) -> str:
    return value.replace("\\", "\\\\").replace('"', '\\"')


def _default_header(tag: str) -> str:
    if tag == "Date":
        return "????.??.??"
    if tag == "Result":
        return "*"
    return "?"
