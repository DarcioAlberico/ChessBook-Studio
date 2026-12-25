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
    opening one, or the unit stays untranslated and is reported.  An empty
    tag, such as a page marker, is one sentinel.  A ``<wbr>`` is dropped from
    a translated unit: it marked where a word of the source could break.

What never changes
    Game headers, movetext lines, diagrams, ``pre``/``code``, scripts, styles,
    SVG, the hidden snapshot, and every attribute.  A unit with no prose at
    all -- a bare line of moves -- is not even sent.

The source stays byte for byte outside the units that are rewritten, because the
person reading the result is often looking at the XHTML in Sigil's editor, not
just at the rendered page.
"""

from __future__ import annotations

import re
from collections.abc import Callable, Iterable, MutableMapping, Sequence
from dataclasses import dataclass, field
from functools import cache

from sigil_chess._core import call
from sigil_chess.core.comment_translate import (
    TranslationAborted,
    TranslationIntegrityError,
    TranslationReport,
    run_translation,
)
from sigil_chess.core.glossary import Rule

__all__ = [
    "DocumentTranslation",
    "Element",
    "Raw",
    "Text",
    "Unit",
    "chess_token_pattern",
    "convert_notation",
    "declare_language",
    "declared_language",
    "has_prose",
    "in_source_script",
    "parse_xhtml",
    "prepare_document",
    "script_language",
    "serialize",
    "took_effect",
    "translate_documents",
]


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
    nodes: list[Text | Raw | Element] = [root]
    for parent, kind, source, *rest in call("translate.parse_xhtml", {"text": text}):
        if kind == "element":
            tag, close_tag, attributes = rest
            node = Element(tag, source, close_tag, attributes=attributes)
        else:
            node = Text(source) if kind == "text" else Raw(source)
        nodes[parent].children.append(node)
        nodes.append(node)
    return root


def serialize(node: Text | Raw | Element) -> str:
    if isinstance(node, (Text, Raw)):
        return node.raw
    return node.open_tag + "".join(serialize(child) for child in node.children) + node.close_tag


@cache
def chess_token_pattern(language: str | None) -> re.Pattern[str]:
    """A regex for notation as a *language* book prints it, English included.

    Piece letters come from :data:`sigil_chess.core.san.PIECE_LETTERS`, so a
    Russian book's ``Кf3`` and ``Крg1`` are recognised as well as ``Nf3``; the
    Unicode figurines are accepted everywhere.  Move numbers, castling, NAG
    codes and ``[%...]`` commands are covered too.  Word boundaries are
    Unicode-aware, so a Cyrillic word ending in ``К`` does not start a move.
    """
    return re.compile(call("translate.chess_token_source", {"language": language}))


def convert_notation(token: str, source: str, target: str) -> str:
    """Rewrite the piece letters of one token from *source* into *target*.

    Only the letters change: the evaluation marks stay, ``0-0`` keeps its
    zeros, and a token the parser does not understand comes back untouched.
    A token whose letters do not belong to *source* is left alone as well --
    in a Russian book an ``Nf3`` is most likely a letter drawn by a chess
    font, and that letter must keep pointing at the same glyph.
    """
    return call(
        "translate.convert_notation", {"text": token, "source": source, "target": target}
    )


def has_prose(protected: str) -> bool:
    """Is there anything to translate once the sentinels are taken out?"""
    return call("translate.has_prose", {"text": protected})


def in_source_script(text: str, source: str | None) -> bool:
    """Does *text* contain letters of the script *source* is written in?

    Always true for a Latin-script source, where nothing cheap tells one
    language from another; the service is trusted there.
    """
    return call("translate.in_source_script", {"text": text, "source": source})


@dataclass
class Unit:
    """One translation unit: what the service sees of an element."""

    protected: str
    #: What each sentinel stands for: "open", "close", "opaque", "san", "unit".
    kinds: list[str]
    translated: str | None = None  # protected form, after the service


@dataclass
class DocumentTranslation:
    """One XHTML document on its way through the translator."""

    name: str
    source_text: str
    #: The language its notation was read in.
    language: str | None
    units: list[Unit]

    def result(self, *, source: str, target: str, convert: bool, set_language: bool = True) -> str:
        """The document with every translated unit written back."""
        return call(
            "translate.render",
            {
                "text": self.source_text,
                "language": self.language,
                "translated": [unit.translated for unit in self.units],
                "source": source,
                "target": target,
                "convert": convert,
                "set_language": set_language,
            },
        )


def prepare_document(name: str, text: str, *, source: str | None) -> DocumentTranslation:
    """Parse *text* and cut it into units, ready for :func:`translate_documents`."""
    units = call("translate.units", {"text": text, "language": source})
    return DocumentTranslation(name, text, source, [Unit(**unit) for unit in units])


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
    units = [unit for document in documents for unit in document.units]
    try:
        translations, report = run_translation(
            {
                "units": [{"protected": unit.protected, "kinds": unit.kinds} for unit in units],
                "glossary": glossary,
                "source": source,
                "target": target,
                "max_batch_chars": max_batch_chars,
                "max_consecutive_failures": max_consecutive_failures,
            },
            translator,
            cache,
            progress,
        )
    except TranslationAborted as exc:
        translations, report = exc.translations, exc.report

    for unit in units:
        unit.translated = translations.get(unit.protected)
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


def script_language(chapters: Sequence[str]) -> str:
    """A language guess from the alphabet of some *chapters*, or ``""``.

    ``dc:language`` is often wrong on an imported book -- a Russian volume
    tagged ``en`` -- and the wrong source language ruins every batch.  Only
    scripts that are unmistakable are guessed; Latin text says nothing.
    """
    return call("translate.script_language", {"texts": chapters})


def declared_language(metadata: str) -> str:
    """The ``dc:language`` of the package metadata, or ``""``."""
    return call("translate.declared_language", {"text": metadata})


def declare_language(metadata: str, language: str) -> str | None:
    """The metadata with its ``dc:language`` changed, or ``None`` if nothing did."""
    return call("translate.declare_language", {"text": metadata, "language": language})


def verify_markup(translated: str, kinds: Sequence[str]) -> None:
    """Raise unless the answer can be written back as markup.

    Every token has to be there once, and in an order that still nests.  A
    closing tag before its opening tag, or the pairs interleaved (``<i>``
    ``<b>`` ``</i>`` ``</b>``), would be markup that no longer does.
    """
    problem = call("translate.markup_problem", {"text": translated, "kinds": kinds})
    if problem:
        raise TranslationIntegrityError(problem)
