"""Translate the prose of XHTML documents in place, leaving everything else alone.

An EPUB chapter is prose with structure around it: paragraphs of commentary,
headings, list items, table cells -- and, in a chess book, moves, diagrams and
headers that must not change at all.  This module cuts a document into
*translation units*, sends each unit's prose through a translator with every
tag and every move hidden behind a sentinel, and writes the answer back into
the same markup.

What is a unit
    A block element (``p``, ``h1``…``h6``, ``li``, ``td``, ``title``…) or a
    ``span.cb-comment`` (a note run into a line of moves).  A unit that
    contains other units -- a ``div`` holding paragraphs -- translates only
    its own direct text; the nested units are their own.

What the service sees
    The unit's text with each inline tag turned into a sentinel (``<i>`` and
    ``</i>`` become ``⟦3⟧`` and ``⟦4⟧``), each opaque element (a move, an
    image, a code span) turned into one sentinel, and each piece of chess
    notation in the prose turned into one sentinel as well.  The answer must
    bring every sentinel back exactly once and every closing tag after its
    opening one, or the unit stays untranslated and is reported.

What never changes
    Game headers, movetext lines, diagrams, ``pre``/``code``, scripts, styles,
    SVG, the hidden snapshot, and every attribute.  A unit with no prose at
    all -- a bare line of moves -- is not even sent.

The parser here keeps the source byte for byte outside the units it rewrites,
because the person reading the result is often looking at the XHTML in
Sigil's editor, not just at the rendered page.
"""

from __future__ import annotations

import html
import re
from collections.abc import Callable, Iterable, MutableMapping, Sequence
from dataclasses import dataclass, field

from sigil_chess.core.comment_translate import (
    TranslationAborted,
    TranslationIntegrityError,
    TranslationReport,
    translate_texts,
    verify_sentinels,
)
from sigil_chess.core.glossary import Rule
from sigil_chess.core.san import FIGURINES, PIECE_LETTERS, translate_san

__all__ = [
    "DocumentTranslation",
    "Element",
    "Raw",
    "Text",
    "Unit",
    "chess_token_pattern",
    "convert_notation",
    "has_prose",
    "in_source_script",
    "parse_xhtml",
    "prepare_document",
    "serialize",
    "took_effect",
    "translate_documents",
]

# --------------------------------------------------------------------------
# A small XHTML parser that keeps the source
# --------------------------------------------------------------------------

_TOKEN_RE = re.compile(
    r"<!--.*?-->"
    r"|<!\[CDATA\[.*?\]\]>"
    r"|<\?.*?\?>"
    r"|<![^>]*>"
    r"|</\s*([A-Za-z][\w:.-]*)\s*>"
    r"|<([A-Za-z][\w:.-]*)((?:\s+[^\s=/>]+(?:\s*=\s*(?:\"[^\"]*\"|'[^']*'|[^\s\"'>]+))?)*)\s*(/?)>",
    re.S,
)
_ATTR_RE = re.compile(r"([^\s=/>]+)(?:\s*=\s*(?:\"([^\"]*)\"|'([^']*)'|([^\s\"'>]+)))?")

VOID_TAGS = frozenset(
    [
        "area",
        "base",
        "br",
        "col",
        "embed",
        "hr",
        "img",
        "input",
        "link",
        "meta",
        "param",
        "source",
        "track",
        "wbr",
    ]
)

#: Elements whose content is a translation unit of its own.
BLOCK_TAGS = frozenset(
    [
        "p",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "li",
        "dt",
        "dd",
        "td",
        "th",
        "caption",
        "figcaption",
        "blockquote",
        "title",
        "div",
        "section",
        "article",
        "aside",
        "header",
        "footer",
        "nav",
        "main",
        "summary",
        "details",
        "address",
        "legend",
        "label",
        "fieldset",
        "form",
        "body",
    ]
)
#: Classes that also mark a translation unit, whatever the tag.
UNIT_CLASSES = frozenset({"cb-comment"})

#: Elements never entered: their source is copied through unchanged.
SKIP_TAGS = frozenset(
    [
        "script",
        "style",
        "svg",
        "math",
        "pre",
        "code",
        "kbd",
        "samp",
        "var",
        "textarea",
        "select",
        "option",
        "object",
        "iframe",
        "video",
        "audio",
        "canvas",
        "noscript",
    ]
)
SKIP_CLASSES = frozenset(
    {
        "cb-game-header",  # players, event, site: names, not prose
        "cb-diagram",
        "cb-font-board",
        "cb-index-entry",  # a name and its page references
        "cb-index-refs",
        "code",  # the hidden translation snapshot
    }
)
#: Inline elements passed to the service as a single opaque sentinel.
OPAQUE_TAGS = frozenset(["img", "br", "hr", "input", "button"])
OPAQUE_CLASSES = frozenset(
    {
        "cb-move",
        "cb-movenum",
        "cb-nag",
        "cb-piece",
        "cb-elo",
        "cb-eco",
        "cb-date",
        "cb-round",
        "cb-result",
        "cb-game-number",
        "cb-stm-marker",
        "cb-ref",
        "cb-index-name",
        "cb-name",
        "cb-event-name",
        "cb-site",
        "cb-opening-name",
    }
)


@dataclass
class Text:
    raw: str  # as in the source, entities included


@dataclass
class Raw:
    raw: str  # comment, processing instruction, doctype, CDATA


@dataclass
class Element:
    tag: str
    open_tag: str
    close_tag: str
    children: list[Text | Raw | Element] = field(default_factory=list)
    attributes: dict[str, str] = field(default_factory=dict)

    @property
    def classes(self) -> set[str]:
        return set(self.attributes.get("class", "").split())


def parse_xhtml(text: str) -> Element:
    """Parse *text* into a tree whose serialisation is *text* again.

    Tolerant on purpose: an unmatched closing tag is kept as raw text and an
    unclosed element ends where its parent does.  Sigil hands over
    well-formed XHTML, but a translated book is not the place to be strict.
    """
    root = Element("", "", "")
    stack = [root]
    position = 0
    for match in _TOKEN_RE.finditer(text):
        if match.start() > position:
            stack[-1].children.append(Text(text[position : match.start()]))
        position = match.end()
        token = match.group(0)
        closing, opening, raw_attributes, self_closing = match.groups()
        if opening:
            tag = opening.lower()
            element = Element(tag, token, "", attributes=_attributes(raw_attributes or ""))
            stack[-1].children.append(element)
            if not self_closing and tag not in VOID_TAGS:
                stack.append(element)
        elif closing:
            tag = closing.lower()
            for depth in range(len(stack) - 1, 0, -1):
                if stack[depth].tag == tag:
                    stack[depth].close_tag = token
                    del stack[depth:]
                    break
            else:
                stack[-1].children.append(Raw(token))
        else:
            stack[-1].children.append(Raw(token))
    if position < len(text):
        stack[-1].children.append(Text(text[position:]))
    return root


def _attributes(raw: str) -> dict[str, str]:
    attributes = {}
    for match in _ATTR_RE.finditer(raw):
        name = match.group(1).lower()
        value = match.group(2) if match.group(2) is not None else match.group(3)
        if value is None:
            value = match.group(4) or ""
        attributes[name] = html.unescape(value)
    return attributes


def serialize(node: Text | Raw | Element) -> str:
    if isinstance(node, (Text, Raw)):
        return node.raw
    return node.open_tag + "".join(serialize(child) for child in node.children) + node.close_tag


# --------------------------------------------------------------------------
# Chess notation in prose, per source language
# --------------------------------------------------------------------------

_PATTERN_CACHE: dict[str, re.Pattern[str]] = {}


def chess_token_pattern(language: str | None) -> re.Pattern[str]:
    """A regex for notation as a *language* book prints it, English included.

    Piece letters come from :data:`sigil_chess.core.san.PIECE_LETTERS`, so a
    Russian book's ``Кf3`` and ``Крg1`` are recognised as well as ``Nf3``; the
    Unicode figurines are accepted everywhere.  Move numbers, castling, NAG
    codes and ``[%...]`` commands are covered too.  Word boundaries are
    Unicode-aware, so a Cyrillic word ending in ``К`` does not start a move.
    """
    key = (language or "").split("-", 1)[0].lower()
    cached = _PATTERN_CACHE.get(key)
    if cached is not None:
        return cached
    letters = set(FIGURINES.values())
    for code in ("en", key):
        for piece, letter in PIECE_LETTERS.get(code, {}).items():
            if letter and piece != "P":
                letters.add(letter)
    pieces = "|".join(re.escape(letter) for letter in sorted(letters, key=len, reverse=True))
    capture = "[x×:]"
    suffix = r"(?:=?(?:" + pieces + r"))?[+#]*[!?]*"
    # A move number may be glued to the move ("12.Nf3", "14...Фxh7"), so it
    # is the one alternative without the trailing word-boundary guard.
    pattern = re.compile(
        r"(?<!\w)(?:"
        r"\d+\.(?:\.\.)?"
        r"|(?:"
        r"\[%[^\]]*\]"
        r"|\$[0-9]+"
        r"|(?:O|0)-(?:O|0)(?:-(?:O|0))?[+#]*[!?]*"
        rf"|(?:{pieces})[a-h]?[1-8]?{capture}?[a-h][1-8]{suffix}"
        rf"|[a-h]{capture}[a-h][1-8]{suffix}"
        rf"|[a-h][1-8]{suffix}"
        r"|[a-h][1-8][a-h][1-8]"
        r")(?!\w))"
    )
    _PATTERN_CACHE[key] = pattern
    return pattern


_TRAILING_MARKS_RE = re.compile(r"[!?]+$")
_MOVE_NUMBER_RE = re.compile(r"^\d+\.(?:\.\.)?$")


def convert_notation(token: str, source: str, target: str) -> str:
    """Rewrite the piece letters of one token from *source* into *target*.

    Only the letters change: the evaluation marks stay, ``0-0`` keeps its
    zeros, and a token the parser does not understand comes back untouched.
    A token whose letters do not belong to *source* is left alone as well --
    in a Russian book an ``Nf3`` is most likely a letter drawn by a chess
    font, and that letter must keep pointing at the same glyph.
    """
    if source == target or token.startswith(("[%", "$")) or _MOVE_NUMBER_RE.match(token):
        return token
    core = _TRAILING_MARKS_RE.sub("", token)
    marks = token[len(core) :]
    if not core or core.replace("0", "O").startswith("O-O"):
        return token
    source_letters = {
        letter for piece, letter in PIECE_LETTERS.get(source, {}).items() if piece != "P"
    }
    if not source_letters or not any(char.isalpha() and char not in "abcdefghx" for char in core):
        return token
    if core[0] not in "abcdefgh" and not any(core.startswith(letter) for letter in source_letters):
        return token
    try:
        converted = translate_san(core, source=source, target=target)
    except (ValueError, KeyError, IndexError):
        return token
    if not converted or converted == core:
        return token
    return converted + marks


# --------------------------------------------------------------------------
# Units
# --------------------------------------------------------------------------

_SENTINEL = "⟦{index}⟧"
_SENTINEL_RE = re.compile(r"⟦\s*(\d+)\s*⟧")
_WORD_RE = re.compile(r"[^\W\d_]{2,}")


def has_prose(protected: str) -> bool:
    """Is there anything to translate once the sentinels are taken out?"""
    return bool(_WORD_RE.search(_SENTINEL_RE.sub(" ", protected)))


# Languages whose script tells them apart from a Latin-script translation at a
# glance.  A book "in Russian" that is half translated already carries
# Portuguese paragraphs; sending those to the service as Russian would ruin
# them, and a look at the alphabet is enough to keep them out.
_SCRIPTS = {
    "cyrl": (re.compile(r"[\u0400-\u04ff]"), {"ru", "uk", "be", "bg", "sr", "mk", "kk", "ky", "mn"}),
    "grek": (re.compile(r"[\u0370-\u03ff]"), {"el"}),
    "hebr": (re.compile(r"[\u0590-\u05ff]"), {"he"}),
    "arab": (re.compile(r"[\u0600-\u06ff]"), {"ar", "fa", "ur"}),
    "hani": (re.compile(r"[\u3040-\u30ff\u4e00-\u9fff]"), {"zh", "ja"}),
    "hang": (re.compile(r"[\uac00-\ud7af]"), {"ko"}),
}


def in_source_script(text: str, source: str | None) -> bool:
    """Does *text* contain letters of the script *source* is written in?

    Always true for a Latin-script source, where nothing cheap tells one
    language from another; the service is trusted there.
    """
    language = (source or "").split("-", 1)[0].lower()
    for pattern, languages in _SCRIPTS.values():
        if language in languages:
            return bool(pattern.search(text))
    return True


@dataclass
class _Token:
    kind: str  # "open", "close", "opaque", "san", "unit"
    value: str | Unit


@dataclass
class Unit:
    """One translation unit: an element and what the service sees of it."""

    element: Element
    parent: Unit | None = None
    protected: str = ""
    tokens: list[_Token] = field(default_factory=list)
    translated: str | None = None  # protected form, after the service
    #: Spaces at the edges of an inline unit, which separate it from the
    #: moves around it; the service never sees them.
    edges: tuple[str, str] = ("", "")

    @property
    def kinds(self) -> list[str]:
        return [token.kind for token in self.tokens]

    def render(self, *, source: str, target: str, convert: bool) -> str:
        return self.element.open_tag + self._inner(source, target, convert) + self.element.close_tag

    def _inner(self, source: str, target: str, convert: bool) -> str:
        if self.translated is not None:
            values = [self._value(token, source, target, convert) for token in self.tokens]
            return self.edges[0] + _render_text(self.translated, values) + self.edges[1]
        # Untranslated: the source is kept as it is, apart from nested units.
        # A bare line of moves gets its notation converted, because that is
        # all there is to translate in it; a unit with prose that was NOT
        # translated -- it failed, or it is already in another language --
        # stays exactly as it was, letters included.
        nested = {
            id(token.value.element): token.value for token in self.tokens if token.kind == "unit"
        }
        pattern = chess_token_pattern(source) if convert and not has_prose(self.protected) else None

        def emit(node: Text | Raw | Element) -> str:
            if isinstance(node, Raw):
                return node.raw
            if isinstance(node, Text):
                if pattern is None:
                    return node.raw
                text = html.unescape(node.raw)
                changed = pattern.sub(lambda m: convert_notation(m.group(0), source, target), text)
                return node.raw if changed == text else html.escape(changed, quote=False)
            unit = nested.get(id(node))
            if unit is not None:
                return unit.render(source=source, target=target, convert=convert)
            if _is_opaque(node):
                return serialize(node)
            return node.open_tag + "".join(emit(child) for child in node.children) + node.close_tag

        return "".join(emit(child) for child in self.element.children)

    def _value(self, token: _Token, source: str, target: str, convert: bool) -> str:
        if token.kind == "unit":
            return token.value.render(source=source, target=target, convert=convert)  # type: ignore[union-attr]
        if token.kind == "san" and convert:
            return convert_notation(str(token.value), source, target)
        return str(token.value)


def _render_text(protected: str, values: Sequence[str]) -> str:
    """Escape the prose between sentinels, then put the markup back."""
    pieces = []
    position = 0
    for match in _SENTINEL_RE.finditer(protected):
        pieces.append(html.escape(protected[position : match.start()], quote=False))
        pieces.append(values[int(match.group(1))])
        position = match.end()
    pieces.append(html.escape(protected[position:], quote=False))
    return "".join(pieces)


def _is_skipped(element: Element) -> bool:
    return element.tag in SKIP_TAGS or bool(element.classes & SKIP_CLASSES)


def _is_unit(element: Element) -> bool:
    return element.tag in BLOCK_TAGS or bool(element.classes & UNIT_CLASSES)


def _is_opaque(element: Element) -> bool:
    return (
        element.tag in OPAQUE_TAGS or bool(element.classes & OPAQUE_CLASSES) or _is_skipped(element)
    )


#: What XHTML collapses.  Non-breaking and thin spaces are characters.
_LINE_SPACE_RE = re.compile(r"[ \t\r\n\f]+")


def _collapse(text: str) -> str:
    """Whitespace runs become one space; the edges keep one if they had any."""
    return _LINE_SPACE_RE.sub(" ", text)


class _Collector:
    def __init__(self, pattern: re.Pattern[str]) -> None:
        self.pattern = pattern
        self.units: list[Unit] = []

    def collect(self, element: Element) -> None:
        for child in element.children:
            if not isinstance(child, Element) or _is_skipped(child):
                continue
            if _is_unit(child):
                self._unit(child, None)
            else:
                self.collect(child)

    def _unit(self, element: Element, parent: Unit | None) -> Unit:
        unit = Unit(element, parent)
        self.units.append(unit)
        parts: list[str] = []
        self._walk(element, unit, parts)
        text = "".join(parts)
        unit.protected = text.strip()
        if unit.protected and element.tag not in BLOCK_TAGS:
            head, _, tail = text.partition(unit.protected)
            unit.edges = (head, tail)
        return unit

    def _sentinel(self, unit: Unit, kind: str, value: str | Unit) -> str:
        unit.tokens.append(_Token(kind, value))
        return _SENTINEL.format(index=len(unit.tokens) - 1)

    def _walk(self, element: Element, unit: Unit, parts: list[str]) -> None:
        for child in element.children:
            if isinstance(child, Text):
                parts.append(self._protect_text(html.unescape(child.raw), unit))
            elif isinstance(child, Raw):
                parts.append(self._sentinel(unit, "opaque", child.raw))
            elif _is_unit(child) and not _is_skipped(child):
                parts.append(self._sentinel(unit, "unit", self._unit(child, unit)))
            elif _is_opaque(child):
                parts.append(self._sentinel(unit, "opaque", serialize(child)))
            else:
                parts.append(self._sentinel(unit, "open", child.open_tag))
                self._walk(child, unit, parts)
                if child.close_tag:
                    parts.append(self._sentinel(unit, "close", child.close_tag))

    def _protect_text(self, text: str, unit: Unit) -> str:
        text = _collapse(text)
        pieces = []
        position = 0
        for match in self.pattern.finditer(text):
            pieces.append(text[position : match.start()])
            pieces.append(self._sentinel(unit, "san", match.group(0)))
            position = match.end()
        pieces.append(text[position:])
        return "".join(pieces)


# --------------------------------------------------------------------------
# Documents
# --------------------------------------------------------------------------

_LANG_ATTR_RE = re.compile(r"((?:xml:)?lang\s*=\s*)([\"'])([^\"']*)\2", re.I)


@dataclass
class DocumentTranslation:
    """One XHTML document on its way through the translator."""

    name: str
    source_text: str
    root: Element
    units: list[Unit]

    def result(self, *, source: str, target: str, convert: bool, set_language: bool = True) -> str:
        """The document with every translated unit written back."""
        top = {id(unit.element): unit for unit in self.units if unit.parent is None}

        def emit(node: Text | Raw | Element) -> str:
            if isinstance(node, (Text, Raw)):
                return node.raw
            unit = top.get(id(node))
            if unit is not None:
                return unit.render(source=source, target=target, convert=convert)
            return node.open_tag + "".join(emit(child) for child in node.children) + node.close_tag

        text = "".join(emit(child) for child in self.root.children)
        return _set_language(text, target) if set_language else text


def _set_language(text: str, target: str) -> str:
    """Point the ``<html>`` element's language attributes at *target*."""
    match = re.search(r"<html\b[^>]*>", text, re.I)
    if match is None:
        return text
    tag = _LANG_ATTR_RE.sub(
        lambda m: f"{m.group(1)}{m.group(2)}{target}{m.group(2)}", match.group(0)
    )
    return text[: match.start()] + tag + text[match.end() :]


def prepare_document(name: str, text: str, *, source: str | None) -> DocumentTranslation:
    """Parse *text* and cut it into units, ready for :func:`translate_documents`."""
    root = parse_xhtml(text)
    collector = _Collector(chess_token_pattern(source))
    collector.collect(root)
    return DocumentTranslation(name, text, root, collector.units)


def translate_documents(
    documents: Iterable[DocumentTranslation],
    translator: Callable[[str], str],
    *,
    source: str,
    target: str,
    convert_notation: bool = True,
    cache: MutableMapping[str, str] | None = None,
    glossary: Sequence[Rule] = (),
    max_batch_chars: int = 4500,
    max_consecutive_failures: int = 3,
    progress: Callable[[int, int, str], None] | None = None,
) -> tuple[dict[str, str], TranslationReport]:
    """Translate the prose of *documents*; returns ``(name -> new text, report)``.

    Units are gathered across all documents first, so a caption repeated in
    every chapter travels once.  Units without prose are not sent at all;
    their notation is still converted when *convert_notation* is on.  When
    the circuit breaker trips, the run does not raise: ``report.aborted`` is
    set and the documents come back with what was translated before it.
    """
    documents = list(documents)
    by_text: dict[str, list[Unit]] = {}
    foreign = 0
    for document in documents:
        for unit in document.units:
            if not has_prose(unit.protected):
                continue
            if not in_source_script(unit.protected, source):
                foreign += 1
                continue
            by_text.setdefault(unit.protected, []).append(unit)

    def check(protected: str, answer: str) -> None:
        # The same words can stand under different markup in two places, and
        # they share one answer: it has to fit all of them.
        for kinds in {tuple(unit.kinds) for unit in by_text[protected]}:
            verify_markup(answer, kinds)

    try:
        translations, report = translate_texts(
            list(by_text),
            translator,
            cache=cache,
            glossary=glossary,
            source=source,
            target=target,
            max_batch_chars=max_batch_chars,
            max_consecutive_failures=max_consecutive_failures,
            progress=progress,
            # Already protected, markup and all, when the units were cut.
            protect=lambda text: (text, None),
            restore=lambda answer, _tokens: answer,
            check=check,
        )
    except TranslationAborted as exc:
        translations, report = exc.translations, exc.report
    report.skipped = foreign

    for protected, units in by_text.items():
        for unit in units:
            unit.translated = translations.get(protected)
    mark = took_effect(report)
    results = {
        document.name: document.result(
            source=source, target=target, convert=convert_notation, set_language=mark
        )
        for document in documents
    }
    return results, report


def took_effect(report: TranslationReport) -> bool:
    """Did the run translate the book, so it may be declared in the target language?

    A run that was aborted, or that translated nothing, leaves the language
    alone: half a book in Portuguese is not a Portuguese book, and a book
    with nothing translated must not claim to be one.
    """
    return not report.aborted and (report.translated + report.cached) > 0


def verify_markup(translated: str, kinds: Sequence[str]) -> None:
    """Raise unless the answer can be written back as markup.

    Every token has to be there once, and in an order that still nests.  A
    closing tag before its opening tag, or the pairs interleaved (``<i>``
    ``<b>`` ``</i>`` ``</b>``), would be markup that no longer does.
    """
    verify_sentinels(translated, len(kinds))
    problem = _nesting_problem([int(index) for index in _SENTINEL_RE.findall(translated)], kinds)
    if problem:
        raise TranslationIntegrityError(problem)


def _nesting_problem(order: Sequence[int], kinds: Sequence[str]) -> str:
    """Why the tags in *order* do not nest, or an empty string."""
    stack: list[int] = []
    for index in order:
        kind = kinds[index]
        if kind == "open":
            stack.append(index)
        elif kind == "close":
            if not stack:
                return "a closing tag came back before its opening tag"
            opened = stack.pop()
            if _closes(kinds, opened, index) is False:
                return "the service interleaved inline tags"
    if stack:
        return "an opening tag came back without its closing tag"
    return ""


def _closes(kinds: Sequence[str], opened: int, closed: int) -> bool | None:
    """Does token *closed* close token *opened* in the original order?

    In the original protected text tags nest, so the closing tag that matches
    an opening one is found by walking forward from it and counting depth.
    """
    depth = 0
    for index in range(opened + 1, len(kinds)):
        if kinds[index] == "open":
            depth += 1
        elif kinds[index] == "close":
            if depth == 0:
                return index == closed
            depth -= 1
    return None
