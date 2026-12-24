"""Games to XHTML.

Phase 1's typesetter: enough to prove PGN in, book out. It already emits the
canonical ``cb-*`` markup contract from chessbook/SPEC.md §7.2 — including the
``data-fen`` and ``data-uci`` attributes that make a published book readable
back into a game model — so Phase 3's templates refine the presentation without
renegotiating the structure.

What is deliberately not here yet: the New In Chess typographic hierarchy,
variation depth styling, indexes, and chapter grouping. Those are Phase 3.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass, field

from sigil_chess.core.game import Game, Move
from sigil_chess.core.nag import format_nags
from sigil_chess.core.san import translate_san
from sigil_chess.layout.epub import EpubBuilder, comment_html, xml_escape
from sigil_chess.layout.prose import prose_renderer
from sigil_chess.render.fontdiag import (
    FontDiagramOptions,
    css_for_profile,
    render_font_diagram,
)
from sigil_chess.render.fontembed import (
    find_font_file,
    profile_character_set,
    subset_font,
)
from sigil_chess.render.fontprofile import load_profile
from sigil_chess.render.svg import RenderOptions, render_svg

__all__ = ["BookOptions", "BuildResult", "build_book", "game_to_xhtml"]

STYLESHEET = """/* ChessBook Studio - Phase 1 baseline.
   Class names are the stable contract; restyle freely, do not rename. */
body            { font-family: Georgia, "Source Serif 4", serif; line-height: 1.45;
                  margin: 0 6%; }
.cb-game        { margin: 1.4em 0 2em; }
.cb-game-header { page-break-inside: avoid; page-break-after: avoid;
                  border-left: 3px solid currentColor; padding-left: .6em;
                  margin-bottom: .9em; }
.cb-game-header p { margin: .1em 0; }
.cb-game-number { font-weight: 700; font-size: 1.1em; }
.cb-name        { font-variant: small-caps; font-weight: 700; }
.cb-elo         { float: right; font-size: .82em; opacity: .75; }
.cb-event       { font-size: .9em; }
.cb-opening     { font-size: .9em; }
.cb-annotator   { font-size: .85em; font-style: italic; }
.cb-mainline    { font-weight: 700; orphans: 2; widows: 2; }
.cb-movenum     { font-weight: 700; white-space: nowrap; }
.cb-move        { white-space: nowrap; }
.cb-comment     { font-weight: 400; margin: .35em 0; orphans: 2; widows: 2; }
.cb-variation   { font-weight: 400; font-size: .9em; }
.cb-depth-2     { font-size: .86em; }
.cb-depth-3     { font-size: .84em; font-style: italic; }
.cb-nag         { font-weight: 400; white-space: nowrap; }
.cb-diagram     { page-break-inside: avoid; text-align: center;
                  margin: .9em auto; max-width: 45mm; }
.cb-diagram img { width: 100%; height: auto; }
.cb-diagram-caption { position: absolute; right: -1.1em; top: 50%;
                      margin-top: -.3em; font-size: .8em; line-height: 1;
                      opacity: .8; }
.cb-diagram { position: relative; }
.cb-result      { text-align: right; font-weight: 700; }
.cb-svg         { display: block; margin: 0 auto; }
"""

#: The swap that makes the hybrid diagram mode safe.
#:
#: Both diagrams ship. The SVG is hidden wherever the chess font is usable, and
#: revealed where it is not. `@supports (font-family: ...)` is not a real test
#: of whether a font loaded, so the rule is inverted: readers that understand
#: @font-face at all get the font board, and everything older -- which also
#: fails to parse @supports -- keeps the SVG that was visible by default.
#: The safe half: the SVG shows and the font board is hidden. Always emitted
#: in the hybrid mode, because nothing else gives `.cb-svg-fallback` a
#: `display` at all -- without it both diagrams stack.
FALLBACK_BASE_CSS = """
/* The SVG shows and the font board is hidden. This is where a book stops
   unless a chess font was embedded and the reader is modern enough to be
   handed it by the rule that follows -- which is not always written. */
.cb-diagram[data-mode="font-with-svg-fallback"] .cb-font-board { display: none; }
.cb-diagram[data-mode="font-with-svg-fallback"] .cb-svg-fallback {
    display: block; margin: 0 auto;
}
"""

#: The half that hands the page to the font board. Emitted **only when a font
#: was actually embedded**.
#:
#: What this rule tests and what it is used for are not the same thing.
#: `@supports` asks whether the engine can parse a declaration; it cannot ask
#: whether an `@font-face` loaded, and no CSS can -- that question has only a
#: JavaScript answer (`document.fonts.check`), which an EPUB cannot rely on.
#: So this is a proxy for "a reasonably modern engine", and it is honest to
#: say so rather than to call it a fallback.
#:
#: What it must never do is hide the SVG when there is no font to show
#: instead. That happened whenever the font was not embedded -- the author
#: turned embedding off, the font was not installed on the build machine, or
#: the subset failed -- and the book shipped diagrams reading `4t+vWlVmT5`
#: with the correct SVG sitting unused beside them.
FALLBACK_SUPPORTS_CSS = """
@supports (font-variant-ligatures: none) {
    .cb-diagram[data-mode="font-with-svg-fallback"] .cb-font-board {
        display: block;
    }
    .cb-diagram[data-mode="font-with-svg-fallback"] .cb-svg-fallback {
        display: none;
    }
}
"""


#: How diagrams are produced. SVG is the default because it renders everywhere.
#: "font" sets them as text in a chess font -- reflowable, tiny, and faithful to
#: printed practice, but blank in a reader that ignores @font-face. The hybrid
#: ships both and lets the stylesheet choose, which is what a book for unknown
#: readers should use. See chessbook/SPEC.md §5.6.
DIAGRAM_MODES = ("svg", "font", "font-with-svg-fallback")


@dataclass
class BookOptions:
    """How a book is put together."""

    title: str = "Chess Games"
    author: str = ""
    language: str = "en"
    notation_language: str = "en"
    figurine: bool = False
    diagram: RenderOptions = field(default_factory=RenderOptions)
    #: Place a diagram every N plies even where the PGN asked for none. 0 = off.
    auto_diagram_every: int = 0

    diagram_mode: str = "svg"
    font_profile: str = "chessmerida"
    font_border: str = "thin"
    font_square_em: float = 1.0
    #: Subset and embed the chess font. Without it the font mode depends on the
    #: reader already having the font installed, which no reader will.
    embed_font: bool = True

    #: Board width in millimetres for the font mode, so a font diagram comes out
    #: the size the template asks for. 0 keeps ``font_square_em`` and lets the
    #: board scale with the reader's type.
    font_board_mm: float = 0.0

    #: Set figurines in a chess font rather than with the Unicode symbols.
    #:
    #: Independent of ``diagram_mode`` on purpose: a book can want Informator
    #: figurines in its prose and SVG diagrams on its boards, which is a common
    #: combination -- the figurine is a text problem and the diagram is a
    #: picture problem. The font used is ``font_profile``.
    figurine_font: bool = False

    @property
    def uses_font_diagrams(self) -> bool:
        return self.diagram_mode in ("font", "font-with-svg-fallback")

    @property
    def uses_svg_diagrams(self) -> bool:
        return self.diagram_mode in ("svg", "font-with-svg-fallback")


@dataclass
class BuildResult:
    """A finished book, plus what it cost."""

    files: dict[str, bytes]
    game_count: int
    diagram_count: int
    unique_diagrams: int
    embedded_fonts: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)

    @property
    def total_bytes(self) -> int:
        return sum(len(v) for v in self.files.values())


def build_book(games: list[Game], options: BookOptions | None = None) -> BuildResult:
    """Turn a list of games into a complete EPUB, one document per game."""
    opts = options or BookOptions()
    if opts.diagram_mode not in DIAGRAM_MODES:
        raise ValueError(
            f"unknown diagram mode {opts.diagram_mode!r}; "
            f"expected one of {', '.join(DIAGRAM_MODES)}"
        )

    builder = EpubBuilder(
        title=opts.title, author=opts.author, language=opts.language
    )

    # Diagrams are cached by position and options, so a book that shows the
    # same endgame in three chapters ships one file.
    diagram_files: dict[str, str] = {}
    total_diagrams = 0

    for index, game in enumerate(games, start=1):
        xhtml, placed = game_to_xhtml(game, index, opts, diagram_files)
        total_diagrams += placed
        builder.add(f"Text/game_{index:04d}.xhtml", xhtml, in_spine=True)

    for href, svg in diagram_files.items():
        builder.add(href, svg)

    stylesheet = STYLESHEET
    embedded: list[str] = []
    warnings: list[str] = []
    if opts.uses_font_diagrams:
        extra, embedded, warnings = _font_assets(opts, builder)
        stylesheet += "\n" + extra

    builder.add("Styles/chessbook.css", stylesheet)

    return BuildResult(
        files=builder.build(),
        game_count=len(games),
        diagram_count=total_diagrams,
        unique_diagrams=len(diagram_files),
        embedded_fonts=embedded,
        warnings=warnings,
    )


def _font_assets(
    options: BookOptions, builder: EpubBuilder
) -> tuple[str, list[str], list[str]]:
    """Embed the chess font and return the CSS the font mode needs.

    When the font cannot be found or subset, the book is still built: in the
    hybrid mode it simply falls back to the SVG everywhere, which is a degraded
    book rather than no book. The reason is reported so nobody has to guess why
    the diagrams look different.
    """
    profile = load_profile(options.font_profile)
    warnings: list[str] = []
    embedded: list[str] = []
    href = ""

    if options.embed_font:
        path = find_font_file(profile)
        if path is None:
            warnings.append(
                f"{profile.display_name} is not installed on this machine, so it "
                "could not be embedded."
            )
        else:
            characters = profile_character_set(profile, border=options.font_border)
            try:
                font = subset_font(
                    path,
                    characters,
                    symbol_encoded=profile.symbol_encoded,
                    family=profile.family,
                )
            # A font file on the reader's machine is arbitrary input, and a
            # damaged one must cost the diagrams their font, not the book its
            # build. `subset_font` reports what it can diagnose as ValueError;
            # anything else means the file broke a library assumption, which is
            # still the font's problem and not this book's.
            except ValueError as exc:
                warnings.append(str(exc))
            except Exception as exc:
                warnings.append(
                    f"{profile.display_name} could not be subset "
                    f"({type(exc).__name__}: {exc}), so it was not embedded."
                )
            else:
                href = f"Fonts/{profile.identifier}.ttf"
                builder.add(href, font.data, media_type=font.media_type)
                embedded.append(profile.identifier)

    css = css_for_profile(
        profile,
        font_href=f"../{href}" if href else "",
        square_em=options.font_square_em,
        square_mm=options.font_board_mm,
        border=options.font_border,
    )
    if options.diagram_mode == "font-with-svg-fallback":
        css += FALLBACK_BASE_CSS
        # Only hand the page to the font board when there is a font to show.
        # `href` is empty in three cases -- embedding turned off, the font not
        # installed here, the subset failed -- and in all three the SVG must
        # stay visible. Keying on the rule rather than on the reason means a
        # fourth way of failing gets the same treatment.
        if href:
            css += FALLBACK_SUPPORTS_CSS
        elif not warnings:
            # The other two paths already explain themselves. This one is a
            # deliberate setting, and its consequence -- a hybrid book that is
            # SVG everywhere -- is worth saying out loud.
            warnings.append(
                "The chess font was not embedded, so the hybrid diagrams fall "
                "back to SVG everywhere."
            )
    return css, embedded, warnings


#: Appended to a chess font's own family to name its figurine subset. The
#: licence check in `sigil_chess.validate` strips it back off, so that a font
#: whose redistribution has to be established is still recognised here.
FIGURINE_SUFFIX = " Figurine"


def figurine_family(profile_family: str) -> str:
    """The CSS family name a figurine font is embedded under.

    Its own family, not the diagram font's, even when both come from the same
    file: the two subsets address the same letters differently -- ``N`` is a
    knight in one and nothing at all in the other -- so a book that used one
    name for both would render whichever loaded last.

    Built from the font's real family rather than the profile id, because the
    name travels into the book's stylesheet where a reader may read it, and
    because the licence check finds "Chess Merida" in it.
    """
    return f"{profile_family}{FIGURINE_SUFFIX}"


def _figurine_assets(
    options: BookOptions, builder: EpubBuilder
) -> tuple[str, str, list[str]]:
    """Embed a font whose notation letters draw pieces.

    Returns the CSS, the family to set on ``.cb-piece``, and any warnings. An
    empty family means it could not be built, and the caller falls back to the
    Unicode figurine -- a book with ``♘f3`` where it wanted an Informator N is
    a book with a different look, not a broken one.
    """
    from sigil_chess.core.san import figurine_letters
    from sigil_chess.render.fontembed import figurine_font

    profile = load_profile(options.font_profile)
    path = find_font_file(profile)
    if path is None:
        return "", "", [
            f"{profile.display_name} is not installed on this machine, so "
            "figurines were set with the Unicode symbols instead."
        ]

    family = figurine_family(profile.family or profile.display_name)
    try:
        font = figurine_font(
            profile,
            path,
            figurine_letters(options.notation_language),
            family=family,
        )
    except Exception as exc:
        return "", "", [
            f"{profile.display_name} could not be re-addressed for figurines "
            f"({type(exc).__name__}: {exc}); the Unicode symbols were used."
        ]

    href = f"Fonts/{profile.identifier}-figurine.ttf"
    builder.add(href, font.data, media_type=font.media_type)
    css = (
        "@font-face {\n"
        f'  font-family: "{family}";\n'
        f'  src: url("../{href}");\n'
        "  font-weight: normal;\n"
        "  font-style: normal;\n"
        "}\n\n"
        ".cb-piece {\n"
        f'  font-family: "{family}";\n'
        # 1em, not more. These glyphs are drawn to fill the em square they
        # would occupy on a board, so they already stand taller than the
        # letters beside them; 1.15em was tried first, on the reasoning that a
        # piece reads small next to text, and in a reader it came out
        # oversized and riding above the baseline.
        "  font-size: 1em;\n"
        "  line-height: 1;\n"
        "  font-variant-ligatures: none;\n"
        "}\n"
    )
    return css, family, []


def game_to_xhtml(
    game: Game,
    number: int,
    options: BookOptions,
    diagram_files: dict[str, str] | None = None,
) -> tuple[str, int]:
    """Render one game as an XHTML document.

    Returns the document and how many diagrams it placed. When
    *diagram_files* is supplied, rendered SVGs are added to it keyed by href,
    and the caller is responsible for putting them in the package.
    """
    sink = diagram_files if diagram_files is not None else {}
    body: list[str] = [_header(game, number)]
    counter = _DiagramCounter()

    if game.comment_before:
        body.append(_comment_blocks(game.comment_before, options))

    body.append('<div class="cb-moves">')
    body.extend(_render_line(game, game.moves, 0, options, sink, counter))
    body.append("</div>")
    body.append(f'<p class="cb-result">{xml_escape(_result_glyph(game.result))}</p>')

    return _document(_title(game, number), options.language, "\n".join(body)), counter.placed


def _title(game: Game, number: int) -> str:
    """A navigation label for the game.

    PGN fills missing tags with "?", so a game without players must not be
    listed in the table of contents as "? - ?".
    """
    white, black = _named(game.white), _named(game.black)
    if white and black:
        return f"{white} - {black}"
    if game.event and game.event != "?":
        return game.event
    return f"Game {number}"


def _named(value: str) -> str:
    return "" if value.strip() in ("", "?", "-") else value.strip()


# --------------------------------------------------------------------------
# Pieces of the document
# --------------------------------------------------------------------------


class _DiagramCounter:
    def __init__(self) -> None:
        self.placed = 0
        self.plies_since = 0


def _header(game: Game, number: int) -> str:
    rows = [
        '<header class="cb-game-header">',
        f'<p class="cb-game-number">{number}</p>',
    ]
    for colour, css in (("white", "cb-white"), ("black", "cb-black")):
        name = _named(game.white if colour == "white" else game.black)
        if not name:
            continue
        elo = game.elo(colour)
        elo_span = f'<span class="cb-elo">{xml_escape(elo)}</span>' if elo else ""
        rows.append(
            f'<p class="cb-player {css}">{elo_span}'
            f'<span class="cb-name">{xml_escape(name)}</span></p>'
        )

    event_bits = [
        f'<span class="cb-event-name">{xml_escape(game.event)}</span>'
        if game.event and game.event != "?"
        else "",
        f'<span class="cb-site">{xml_escape(game.site)}</span>'
        if game.site and game.site != "?"
        else "",
        f'<span class="cb-round">({xml_escape(game.round)})</span>'
        if game.round and game.round not in ("?", "-")
        else "",
        f'<time class="cb-date">{xml_escape(game.date)}</time>'
        if game.date and game.date != "????.??.??"
        else "",
    ]
    event_line = " ".join(bit for bit in event_bits if bit)
    if event_line:
        rows.append(f'<p class="cb-event">{event_line}</p>')

    if game.eco or game.opening_name:
        opening = [
            f'<span class="cb-opening-name">{xml_escape(game.opening_name)}</span>'
            if game.opening_name
            else "",
            f'<span class="cb-eco">{xml_escape(game.eco)}</span>' if game.eco else "",
        ]
        rows.append(f'<p class="cb-opening">{" ".join(b for b in opening if b)}</p>')

    if game.annotator and game.annotator != "?":
        rows.append(
            f'<p class="cb-annotator">Notes by {xml_escape(game.annotator)}</p>'
        )

    rows.append("</header>")
    return "\n".join(rows)


def _render_line(
    game: Game,
    moves: list[Move],
    depth: int,
    options: BookOptions,
    sink: dict[str, str],
    counter: _DiagramCounter,
) -> list[str]:
    """Render a run of moves, splitting the paragraph wherever prose intrudes."""
    out: list[str] = []
    css = "cb-mainline" if depth == 0 else f"cb-variation cb-depth-{depth}"
    buffer: list[str] = []
    needs_number = True

    def flush() -> None:
        nonlocal buffer
        if buffer:
            out.append(f'<p class="cb-line {css}">{" ".join(buffer)}</p>')
            buffer = []

    for move in moves:
        if move.comment_before:
            flush()
            out.append(_comment_blocks(move.comment_before, options))
            needs_number = True

        buffer.append(_move_span(move, options, force_number=needs_number))
        needs_number = False
        # Only main-line plies count towards diagram spacing. Counting a deep
        # variation's moves would fire a diagram the moment the text returns to
        # the game, which is never where one belongs.
        if depth == 0:
            counter.plies_since += 1

        if move.nags:
            symbols = format_nags(move.nags)
            if symbols:
                buffer.append(f'<span class="cb-nag">{xml_escape(symbols)}</span>')

        wants_diagram = move.diagram is not None or (
            options.auto_diagram_every
            and counter.plies_since >= options.auto_diagram_every
            and depth == 0
        )
        if wants_diagram and move.fen_after:
            flush()
            out.append(_diagram(move, options, sink, counter))
            needs_number = True

        if move.comment_after:
            flush()
            out.append(_comment_blocks(move.comment_after, options))
            needs_number = True

        for variation in move.variations:
            flush()
            out.extend(
                _render_line(game, variation, depth + 1, options, sink, counter)
            )
            needs_number = True

    flush()
    return out


def _comment_blocks(text: str, options: BookOptions) -> str:
    def show(san: str) -> str:
        return xml_escape(
            translate_san(
                san,
                source="en",
                target=options.notation_language,
                figurine=options.figurine,
            )
        )

    return comment_html(
        text,
        prose_renderer(
            text,
            language=options.notation_language,
            figurine=options.figurine,
            show=show,
        ),
    )


def _move_span(move: Move, options: BookOptions, *, force_number: bool) -> str:
    san = translate_san(
        move.san,
        source="en",
        target=options.notation_language,
        figurine=options.figurine,
    )
    prefix = move.number_prefix(force=force_number)
    number = f'<span class="cb-movenum">{prefix}</span>' if prefix else ""
    return (
        f'{number}<span class="cb-move" data-uci="{xml_escape(move.uci)}" '
        f'data-fen="{xml_escape(move.fen_after)}">{xml_escape(san)}</span>'
    )


def _diagram(
    move: Move,
    options: BookOptions,
    sink: dict[str, str],
    counter: _DiagramCounter,
) -> str:
    counter.placed += 1
    counter.plies_since = 0
    stm = "b" if " b " in move.fen_after else "w"

    parts: list[str] = []
    fen = move.fen_after
    alt = ""

    if options.uses_font_diagrams:
        text = render_font_diagram(
            fen,
            FontDiagramOptions(
                profile=options.font_profile,
                orientation=options.diagram.orientation,
                border=options.font_border,
                square_em=options.font_square_em,
            ),
        )
        fen, alt = text.fen, text.alt_text
        parts.append(text.to_xhtml())

    if options.uses_svg_diagrams:
        result = render_svg(fen, options.diagram)
        href = f"Images/dg_{result.cache_key}.svg"
        sink.setdefault(href, result.svg)
        fen, alt = result.fen, alt or result.alt_text
        css = "cb-svg-fallback" if options.uses_font_diagrams else "cb-svg"
        parts.append(
            f'<img class="{css}" src="../{href}" alt="{xml_escape(result.alt_text)}"/>'
        )

    mode = f' data-mode="{options.diagram_mode}"'
    return (
        f'<figure class="cb-diagram" data-fen="{xml_escape(fen)}" '
        f'data-stm="{stm}"{mode}>{"".join(parts)}</figure>'
    )


def _document(title: str, language: str, body: str) -> str:
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<!DOCTYPE html>\n"
        '<html xmlns="http://www.w3.org/1999/xhtml" '
        f'lang="{xml_escape(language)}" xml:lang="{xml_escape(language)}">\n'
        "<head>\n"
        f"  <title>{xml_escape(title)}</title>\n"
        '  <meta charset="utf-8"/>\n'
        '  <link rel="stylesheet" type="text/css" href="../Styles/chessbook.css"/>\n'
        "</head>\n"
        "<body>\n"
        '<section class="cb-game">\n'
        f"{body}\n"
        "</section>\n"
        "</body>\n"
        "</html>\n"
    )


def _result_glyph(result: str) -> str:
    return {"1/2-1/2": "½-½"}.get(result, result)
