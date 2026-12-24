"""Setting a game the way a chess book does.

The Phase 1 renderer in :mod:`sigil_chess.layout.basic` proved the path and
fixed the markup contract. This one does the typography: the conventions a
reader of published chess books reads without noticing, and misses immediately
when they are absent.

What those conventions actually are
-----------------------------------
**Move numbers appear where they are needed and nowhere else.** White's move
takes ``12.``; Black's takes nothing at all — unless something interrupted the
line, in which case it takes ``12…`` so the reader is not lost. Printing
``12…`` after every white move is the commonest tell of a generated book.

**Variations nest with alternating delimiters.** A first-level variation is in
parentheses, a second in brackets, a third in parentheses again. Three levels of
parentheses is unreadable.

**Assessment symbols belong to the move before them.** ``⩲`` must never begin a
line, so it is joined to the preceding move with a word joiner.

**The header block never splits from its first move**, and a diagram never
splits across a page.

See chessbook/MARKUP.md for the class names, which are frozen.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass, field

from sigil_chess.core.game import Game, Move
from sigil_chess.core.nag import format_nags
from sigil_chess.core.pgn import comment_paragraphs
from sigil_chess.core.san import FIGURINES, PIECE_LETTERS, parse_san, translate_san
from sigil_chess.layout.epub import comment_html, xml_escape
from sigil_chess.layout.prose import prose_renderer

__all__ = ["TypesetOptions", "TypesetResult", "typeset_game"]

#: Zero-width joiner that stops a line breaking before a symbol.
WORD_JOINER = "⁠"
#: Non-breaking thin space, used between a move number and its move.
THIN_NBSP = " "

#: Variation delimiters by depth, cycling. Publishers alternate so that a
#: reader can see at a glance how deep a line is nested.
DELIMITERS = (("(", ")"), ("[", "]"), ("{", "}"))


@dataclass
class TypesetOptions:
    """Typographic choices for one book."""

    notation_language: str = "en"
    figurine: bool = True
    #: Draw the figurine with a chess font instead of the Unicode symbol.
    #:
    #: Empty means Unicode (``♘f3``), which is what most modern books set and
    #: what every reader can render. Naming a family switches to the
    #: Informator look: the move still *reads* ``Nf3`` in the text layer and a
    #: re-addressed font draws the N as a knight. See
    #: :func:`sigil_chess.render.fontembed.figurine_font` for why the letter
    #: stays rather than the glyph being substituted.
    figurine_font_family: str = ""
    castling: str = "O-O"
    #: Depth beyond which variations are folded away entirely. 0 means keep all.
    max_variation_depth: int = 0
    #: Print the game number in the header block.
    show_game_number: bool = True
    nag_style: str = "unicode"

    #: Run comments and variations into the paragraph they belong to, the way
    #: the PGN reads, instead of giving each its own block.
    #:
    #: The default splits: a comment interrupts, a variation interrupts, and an
    #: annotated game becomes a column of short paragraphs. Run in, the move,
    #: its note and its variation stay in one breath -- which is how a printed
    #: book sets them and how the PGN was written.
    #:
    #: A move's **second** variation still opens a paragraph of its own. That
    #: is where run-in prose stops helping: two alternatives to the same move,
    #: nested inside one sentence, cannot be told apart while reading.
    #:
    #: A diagram always breaks the paragraph, because a figure is a block and
    #: no option changes that.
    run_in_prose: bool = False

    #: Draw the starting position of a game that begins from a set-up position,
    #: before its first move.
    #:
    #: An exercise or a study *is* that position, and it belongs to no move, so
    #: without this it could not be drawn at all -- an endgame book came out
    #: with zero diagrams and that is how this was found. Off by default: a
    #: collection of games played from the initial position has nothing to
    #: gain, and a template that wants it says so.
    diagram_start_position: bool = False


@dataclass
class TypesetResult:
    """A game rendered to XHTML, and what it contains."""

    html: str
    diagram_fens: list[str] = field(default_factory=list)
    move_count: int = 0
    variation_count: int = 0
    deepest_variation: int = 0


def typeset_game(
    game: Game,
    number: int,
    options: TypesetOptions | None = None,
    *,
    diagram_renderer=None,
) -> TypesetResult:
    """Render one game as a ``cb-game`` section.

    ``diagram_renderer`` is called as ``renderer(move) -> str`` wherever a
    diagram belongs and returns the figure markup. Passing ``None`` typesets the
    game without diagrams, which is what the index and preview paths want.
    """
    opts = options or TypesetOptions()
    state = _State(opts, diagram_renderer)

    body = [
        f'<section class="cb-game" id="game-{number:03d}"'
        f'{_attr("data-eco", game.eco)}{_attr("data-result", game.result)}>',
        _header(game, number, opts),
    ]

    # The set-up position, before anything is said about it. In an exercise
    # book the diagram is the question and the prose is the hint, so the
    # diagram comes first.
    #
    # Either the design asks for it, or the author did with a `{[#]}` before
    # the first move. An explicit request outranks a template default: a book
    # that says "print this position" means it whatever design it is set in.
    wants_start = opts.diagram_start_position or game.start_diagram
    if wants_start and game.start_fen and diagram_renderer is not None:
        body.append(diagram_renderer(game.start_fen))
        state.diagram_fens.append(game.start_fen)

    if game.comment_before:
        body.append(_comment_blocks(game.comment_before, opts))

    body.append('<div class="cb-moves">')
    render = _render_line_run_in if opts.run_in_prose else _render_line
    body.extend(render(game.moves, 0, state))
    body.append("</div>")
    body.append(f'<p class="cb-result">{xml_escape(_result_glyph(game.result))}</p>')
    body.append("</section>")

    return TypesetResult(
        html="\n".join(body),
        diagram_fens=state.diagram_fens,
        move_count=state.move_count,
        variation_count=state.variation_count,
        deepest_variation=state.deepest,
    )


class _State:
    def __init__(self, options: TypesetOptions, renderer) -> None:
        self.options = options
        self.renderer = renderer
        self.diagram_fens: list[str] = []
        self.move_count = 0
        self.variation_count = 0
        self.deepest = 0


# --------------------------------------------------------------------------
# Header
# --------------------------------------------------------------------------


def _header(game: Game, number: int, options: TypesetOptions) -> str:
    rows = ['<header class="cb-game-header">']
    if options.show_game_number:
        rows.append(f'<p class="cb-game-number">{number}</p>')

    for colour, css in (("white", "cb-white"), ("black", "cb-black")):
        name = _present(game.white if colour == "white" else game.black)
        if not name:
            continue
        elo = game.elo(colour)
        # The rating is floated right, so it must precede the name in source
        # order or readers without float support drop it to the next line.
        rating = f'<span class="cb-elo">{xml_escape(elo)}</span>' if elo else ""
        rows.append(
            f'<p class="cb-player {css}">{rating}'
            f'<span class="cb-name">{xml_escape(name)}</span></p>'
        )

    event = _event_line(game)
    if event:
        rows.append(f'<p class="cb-event">{event}</p>')

    opening = _opening_line(game)
    if opening:
        rows.append(f'<p class="cb-opening">{opening}</p>')

    annotator = _present(game.annotator)
    if annotator:
        rows.append(
            f'<p class="cb-annotator">Notes by {xml_escape(annotator)}</p>'
        )

    rows.append("</header>")
    return "\n".join(rows)


def _event_line(game: Game) -> str:
    parts = []
    if _present(game.event):
        parts.append(f'<span class="cb-event-name">{xml_escape(game.event)}</span>')
    if _present(game.site):
        parts.append(f'<span class="cb-site">{xml_escape(game.site)}</span>')
    if _present(game.round):
        parts.append(f'<span class="cb-round">({xml_escape(game.round)})</span>')
    if _present(game.date, extra=("????.??.??",)):
        iso = _iso_date(game.date)
        stamp = f' datetime="{iso}"' if iso else ""
        parts.append(f'<time class="cb-date"{stamp}>{xml_escape(game.date)}</time>')
    return " ".join(parts)


def _opening_line(game: Game) -> str:
    parts = []
    if game.opening_name:
        parts.append(
            f'<span class="cb-opening-name">{xml_escape(game.opening_name)}</span>'
        )
    if game.eco:
        parts.append(f'<span class="cb-eco">{xml_escape(game.eco)}</span>')
    return " ".join(parts)


def _iso_date(pgn_date: str) -> str:
    """Turn ``2024.08.24`` into ``2024-08-24``, or nothing if it is incomplete.

    PGN dates use ``?`` for unknown parts. A partial date is printed as written
    but gets no machine-readable ``datetime``, since half a date is not one.
    """
    parts = pgn_date.split(".")
    if len(parts) != 3 or any("?" in part for part in parts):
        return ""
    return "-".join(parts)


# --------------------------------------------------------------------------
# Moves
# --------------------------------------------------------------------------


class _Flow:
    """One paragraph being assembled, and the blocks already finished.

    Run-in prose needs a buffer that survives across recursion: a variation
    nested inside a sentence writes into the *same* paragraph as the move it
    hangs off, and only a diagram or a second alternative ends it. Passing a
    list and a closure down four levels of recursion is how that goes wrong,
    so it is an object.
    """

    def __init__(self, css: str):
        self.css = css
        self.out: list[str] = []
        self.buffer: list[str] = []
        self._pending = ""

    def prefix(self, html: str) -> None:
        """Attach *html* to the front of the next token, with no space.

        An opening bracket belongs to the move after it, not beside it: the
        tokens are joined with spaces, so a bracket added on its own comes out
        as ``( 2…Nf6`` -- which is not how anybody sets a variation.
        """
        self._pending += html

    def add(self, html: str) -> None:
        if self._pending:
            html = self._pending + html
            self._pending = ""
        self.buffer.append(html)

    def join(self, html: str) -> None:
        """Attach to the previous token with no space -- a NAG, a bracket."""
        if self.buffer:
            self.buffer[-1] += html
        else:
            self.buffer.append(html)

    def flush(self) -> None:
        if self.buffer:
            self.out.append(
                f'<p class="cb-line {self.css} cb-run-in">{" ".join(self.buffer)}</p>'
            )
            self.buffer = []

    def block(self, html: str) -> None:
        """A figure or a paragraph that cannot live inside the current one."""
        self.flush()
        self.out.append(html)


def _render_line_run_in(moves: list[Move], depth: int, state: _State) -> list[str]:
    """Render the main line in paragraphs of its own, with the notes run in.

    The counterpart of :func:`_render_line`. Kept as a separate function rather
    than a flag threaded through that one: the two make opposite decisions at
    every point where something interrupts, and a single function doing both
    would be a chain of ``if run_in`` that neither reader could follow.

    The shape is what a printed book does:

    * a **stretch of main line** is a paragraph, and nothing else is in it;
    * everything hanging off the move where that stretch stopped -- the note,
      the variation, its sub-variations -- is the next paragraph, run together
      the way the PGN wrote them;
    * a **second** alternative to the same move is a paragraph again, because
      two lines answering one question cannot be told apart run together;
    * then the main line resumes, in a new paragraph of its own.

    The default design gives each of those its own block *and* breaks the main
    line at every one; this keeps the breaks that carry meaning and drops the
    rest.
    """
    if state.options.max_variation_depth and depth > state.options.max_variation_depth:
        return []

    state.deepest = max(state.deepest, depth)
    main = _Flow("cb-mainline")
    _emit_main_line_run_in(moves, state, main)
    main.flush()
    return main.out


def _emit_main_line_run_in(moves: list[Move], state: _State, main: _Flow) -> None:
    """Write the main line into *main*, breaking where the notes begin."""
    restate = True

    for move in moves:
        # A note *before* a move belongs to what follows, so it opens the
        # annotation block rather than closing the previous one.
        pending_before = move.comment_before

        if pending_before:
            main.flush()
            main.out.append(_comment_blocks(pending_before, state.options))
            restate = True

        main.add(_move_html(move, state, restate=restate))
        state.move_count += 1
        restate = False

        if move.nags:
            symbol = format_nags(move.nags, state.options.nag_style)
            if symbol:
                codes = " ".join(str(c) for c in move.nags)
                main.join(
                    f'{WORD_JOINER}<span class="cb-nag" data-nag="{codes}">'
                    f"{xml_escape(symbol)}</span>"
                )

        if move.diagram is not None and state.renderer is not None:
            main.block(state.renderer(move.fen_after))
            state.diagram_fens.append(move.fen_after)
            restate = True

        note = move.comment_after
        # A limit of one level or more never folds a first-level variation.
        variations = move.variations

        if not note and not variations:
            continue

        # The main line stops here and gets its paragraph.
        main.flush()
        restate = True

        if not variations:
            main.out.append(_comment_blocks(note, state.options))
            continue

        for index, variation in enumerate(variations):
            state.variation_count += 1
            state.deepest = max(state.deepest, 1)
            opener, closer = DELIMITERS[0]

            block = _Flow("cb-variation cb-depth-1")
            if index == 0 and note:
                # The note and the line it introduces, in one breath, which is
                # how the PGN has them and how a book sets them.
                _run_in_comment(block, note, state.options, introduces=True)
            block.prefix(opener)
            _emit_run_in(variation, 1, state, block, restate=True)
            block.join(closer)
            block.flush()
            main.out.extend(block.out)


def _run_in_comment(
    flow: _Flow, text: str, options: TypesetOptions, *, introduces: bool = False
) -> None:
    """Run a note into the sentence -- unless it has paragraphs of its own.

    One paragraph goes in line with the moves, as run-in prose does. Any
    other is a paragraph: it stands as a block, because a blank line the
    annotator left is not something to fold back into a sentence. Which one
    stays in line depends on what the note is attached to: a note *after* a
    move keeps its first paragraph beside that move; a note that
    *introduces* what follows -- a move, a variation -- keeps its last.
    """
    render = _prose(text, options)
    parts = comment_paragraphs(text) or [""]
    inline = len(parts) - 1 if introduces else 0
    for index, part in enumerate(parts):
        if index == inline:
            flow.add(f'<span class="cb-comment">{render(part)}</span>')
        else:
            flow.block(f'<p class="cb-comment">{render(part)}</p>')


def _emit_run_in(
    moves: list[Move], depth: int, state: _State, flow: _Flow, *, restate: bool
) -> None:
    """Write *moves* into *flow*, in the order the PGN has them."""
    for move in moves:
        if move.comment_before:
            _run_in_comment(flow, move.comment_before, state.options, introduces=True)
            restate = True

        flow.add(_move_html(move, state, restate=restate))
        state.move_count += 1
        restate = False

        if move.nags:
            symbol = format_nags(move.nags, state.options.nag_style)
            if symbol:
                codes = " ".join(str(c) for c in move.nags)
                flow.join(
                    f'{WORD_JOINER}<span class="cb-nag" data-nag="{codes}">'
                    f"{xml_escape(symbol)}</span>"
                )

        if move.diagram is not None and state.renderer is not None:
            # A figure is a block. Nothing run-in about it, and after it the
            # move number has to be stated again or the reader has lost it.
            flow.block(state.renderer(move.fen_after))
            state.diagram_fens.append(move.fen_after)
            restate = True

        if move.comment_after:
            _run_in_comment(flow, move.comment_after, state.options)
            # A note between the two halves of a move: the reader needs the
            # number back even though the paragraph did not break.
            restate = True

        limit = state.options.max_variation_depth
        if move.variations and not (limit and depth + 1 > limit):
            _run_in_variations(move.variations, depth + 1, state, flow)
            restate = True


def _run_in_variations(
    variations: list[list[Move]], depth: int, state: _State, flow: _Flow
) -> None:
    """Write the alternatives to one move, themselves at *depth*, into *flow*."""
    state.deepest = max(state.deepest, depth)
    opener, closer = DELIMITERS[(depth - 1) % len(DELIMITERS)]
    for index, variation in enumerate(variations):
        state.variation_count += 1
        if index == 0:
            # Into the same sentence, where the PGN put it.
            flow.prefix(opener)
            _emit_run_in(variation, depth, state, flow, restate=True)
            flow.join(closer)
        else:
            # The second alternative to the same move gets its own
            # paragraph: two lines answering the same question, run
            # together, cannot be told apart while reading.
            flow.flush()
            inner = _Flow(f"cb-variation cb-depth-{depth}")
            inner.prefix(opener)
            _emit_run_in(variation, depth, state, inner, restate=True)
            inner.join(closer)
            inner.flush()
            flow.out.extend(inner.out)


def _render_line(moves: list[Move], depth: int, state: _State) -> list[str]:
    """Render a run of moves at *depth*, splitting where prose interrupts."""
    if state.options.max_variation_depth and depth > state.options.max_variation_depth:
        return []

    state.deepest = max(state.deepest, depth)
    css = "cb-mainline" if depth == 0 else f"cb-variation cb-depth-{depth}"
    out: list[str] = []
    buffer: list[str] = []
    # The first move of any line states its number: a variation that began
    # "…Nf6" with no number would leave the reader guessing.
    restate = True

    def flush() -> None:
        nonlocal buffer
        if buffer:
            out.append(f'<p class="cb-line {css}">{" ".join(buffer)}</p>')
            buffer = []

    for move in moves:
        if move.comment_before:
            flush()
            out.append(_comment_blocks(move.comment_before, state.options))
            restate = True

        buffer.append(_move_html(move, state, restate=restate))
        state.move_count += 1
        restate = False

        if move.nags:
            symbol = format_nags(move.nags, state.options.nag_style)
            if symbol:
                # Joined to the move so an assessment never starts a line.
                codes = " ".join(str(c) for c in move.nags)
                buffer[-1] += (
                    f'{WORD_JOINER}<span class="cb-nag" data-nag="{codes}">'
                    f"{xml_escape(symbol)}</span>"
                )

        if move.diagram is not None and state.renderer is not None:
            flush()
            out.append(state.renderer(move.fen_after))
            state.diagram_fens.append(move.fen_after)
            restate = True

        if move.comment_after:
            flush()
            out.append(_comment_blocks(move.comment_after, state.options))
            restate = True

        for variation in move.variations:
            flush()
            state.variation_count += 1
            rendered = _render_line(variation, depth + 1, state)
            if rendered:
                out.extend(_wrap_variation(rendered, depth))
            restate = True

    flush()
    return out


def _wrap_variation(rendered: list[str], parent_depth: int) -> list[str]:
    """Put the delimiters round a variation, alternating by depth."""
    opener, closer = DELIMITERS[parent_depth % len(DELIMITERS)]
    first = rendered[0]

    # The delimiters go inside the first and last paragraphs so they hug the
    # text rather than floating on their own lines.
    rendered = list(rendered)
    rendered[0] = first.replace(">", f">{opener}", 1)
    rendered[-1] = _append_before_close(rendered[-1], closer)
    return rendered


def _append_before_close(html: str, text: str) -> str:
    index = html.rfind("</p>")
    return html[:index] + text + html[index:] if index != -1 else html + text


def _prose(text: str, options: TypesetOptions):
    return prose_renderer(
        text,
        language=options.notation_language,
        figurine=options.figurine,
        show=lambda san: _san_html(san, options),
    )


def _comment_blocks(text: str, options: TypesetOptions) -> str:
    return comment_html(text, _prose(text, options))


def _san_html(english: str, options: TypesetOptions) -> str:
    """One English SAN token as this book prints it."""
    san = translate_san(
        english,
        source="en",
        target=options.notation_language,
        figurine=False,
        castling=options.castling,
    )
    return _figurine_markup(san, english, options) if options.figurine else xml_escape(san)


def _move_html(move: Move, state: _State, *, restate: bool) -> str:
    body = _san_html(move.san, state.options)
    number = ""
    prefix = move.number_prefix(force=restate)
    if prefix:
        # PGN writes "12..."; a book sets "12…". The model keeps the PGN form
        # because export has to round-trip, so the swap belongs here.
        number = (
            f'<span class="cb-movenum">{prefix.replace("...", "…")}</span>{THIN_NBSP}'
        )

    return (
        f'{number}<span class="cb-move"{_attr("data-uci", move.uci)}'
        f'{_attr("data-fen", move.fen_after)}>{body}</span>'
    )


def _figurine_markup(san: str, english: str, options: TypesetOptions) -> str:
    """Wrap a move's piece letter in a figurine span.

    The glyph is marked up rather than substituted so a stylesheet can swap the
    figurine font without the text losing its meaning, and so a search for
    "Nf3" still finds the move.
    """
    token = parse_san(english, language="en")

    def wrap(piece: str, shown: str) -> str:
        return (
            f'<span class="cb-piece" data-piece="{piece}">'
            f"{xml_escape(shown)}</span>"
        )

    def drawn_as(piece: str, letter: str) -> str:
        """What stands for *piece*: the book's letter, or the Unicode symbol."""
        return letter if options.figurine_font_family else FIGURINES[piece]

    if not token.piece:
        head, tail = "", san
    else:
        leads_with_letter = bool(san) and not san[0].isdigit()
        if not leads_with_letter:
            return _promotion_figurine(san, token, options, wrap, drawn_as)
        # The piece is spelled with as many letters as the language uses:
        # the Russian king is two.
        letters = PIECE_LETTERS.get(options.notation_language, PIECE_LETTERS["en"])
        width = len(letters[token.piece])
        head = wrap(token.piece, drawn_as(token.piece, san[:width]))
        tail = san[width:]

    return head + _promotion_figurine(tail, token, options, wrap, drawn_as)


def _promotion_figurine(text, token, options, wrap, drawn_as) -> str:
    """Mark the promoted piece in ``=Q`` the way the moved piece is marked.

    A promotion names a second piece, and it was the only piece in a book that
    stayed a bare letter: ``a8=Q`` beside ``♘f3``, in the same line. Nothing
    downstream could notice, because the promotion tail is written by
    :meth:`SanToken.render` and read back as plain text.

    It matters more than it looks. In the Informator mode the moved piece is a
    letter that a re-addressed font draws as a piece -- so an unmarked ``Q``
    here would be *drawn as a queen anyway* if the rule reached it, and as a
    plain Q if it did not. Marking it says which is meant.
    """
    if not token.promotion or "=" not in text:
        return xml_escape(text)

    before, _, after = text.partition("=")
    if not after:
        return xml_escape(text)
    return (
        f"{xml_escape(before)}="
        f"{wrap(token.promotion, drawn_as(token.promotion, after[0]))}"
        f"{xml_escape(after[1:])}"
    )


# --------------------------------------------------------------------------
# Helpers
# --------------------------------------------------------------------------


def _present(value: str, extra: tuple[str, ...] = ()) -> str:
    """A header value, or an empty string when PGN's placeholders were used."""
    cleaned = (value or "").strip()
    return "" if cleaned in ("", "?", "-", *extra) else cleaned


def _attr(name: str, value: str | None) -> str:
    return f' {name}="{xml_escape(value)}"' if value else ""


def _result_glyph(result: str) -> str:
    return {"1/2-1/2": "½-½"}.get(result, result)
