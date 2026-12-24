"""Assembling a book's files.

This is the plumbing under the layout engine: it knows the shape of an EPUB 3
package and nothing about chess. Phase 1 uses it to prove the PGN-to-book path
end to end; Phase 3's templates build on the same writer rather than growing
their own.

The output is deliberately minimal and standards-plain — no reader-specific
workarounds, no vendor extensions. Compatibility fixes belong in templates,
where they can be justified against a named reader, not buried in the packager.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import html
import re
import uuid
import zipfile
from collections.abc import Callable
from dataclasses import dataclass, field
from pathlib import Path

from sigil_chess.render.xmltext import xml_escape

__all__ = ["BookFile", "EpubBuilder", "comment_html", "write_epub", "xml_escape"]

CONTAINER_XML = """<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"""

_MEDIA_TYPES = {
    ".xhtml": "application/xhtml+xml",
    ".html": "application/xhtml+xml",
    ".css": "text/css",
    ".svg": "image/svg+xml",
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".pgn": "application/x-chess-pgn",
    ".json": "application/json",
    ".ttf": "font/ttf",
    ".otf": "font/otf",
    ".woff2": "font/woff2",
}

_ID_SAFE_RE = re.compile(r"[^A-Za-z0-9_.-]")

#: One diagram figure, from the markup contract in chessbook/MARKUP.md. Not a
#: parser: the audit only has to find the figures and look inside them, and a
#: build that pulled in an XML library to count its own output would be paying
#: for a tree it throws away.
_FIGURE_RE = re.compile(
    r'<figure\b[^>]*\bclass="[^"]*\bcb-diagram\b[^"]*"[^>]*>.*?</figure>',
    re.S | re.I,
)

#: What makes a figure described: a non-empty alt (SVG and raster) or a
#: non-empty aria-label (the chess-font board, which is text).
_DESCRIBED_RE = re.compile(r'\b(?:alt|aria-label)\s*=\s*"[^"]+"', re.I)

#: Stripped before the test above. The caption carries the side-to-move
#: marker, and that marker has an `aria-label` of its own -- "White to move".
#: Left in, it matched for every figure ever emitted, so the audit answered
#: yes without ever looking at the board and the book's `accessModeSufficient`
#: became a constant. The promise it makes is that a reader who cannot see the
#: diagrams can still read the whole book; knowing which side moves does not
#: make that true.
_CAPTION_RE = re.compile(r"<figcaption\b.*?</figcaption>", re.S | re.I)

#: The accessibility summary, in the languages the templates already ship
#: notation for. A summary in a language the reader does not read is a summary
#: that does not do its job, and this is the one piece of prose the book emits
#: on its own behalf rather than the author's.
_SUMMARY_DESCRIBED = {
    "en": ("All {count} chess diagrams carry the position written out piece by "
           "piece, so the book can be read in full without seeing them. "
           "Navigation is by headings and table of contents."),
    "pt": ("Todos os {count} diagramas de xadrez trazem a posição escrita peça "
           "a peça, de modo que o livro pode ser lido por inteiro sem vê-los. "
           "A navegação é por títulos e sumário."),
    "es": ("Los {count} diagramas de ajedrez incluyen la posición escrita pieza "
           "por pieza, de modo que el libro puede leerse por completo sin "
           "verlos. La navegación es por encabezados y tabla de contenidos."),
    "de": ("Alle {count} Schachdiagramme enthalten die Stellung Figur für Figur "
           "ausgeschrieben, sodass das Buch vollständig gelesen werden kann, "
           "ohne sie zu sehen. Navigation über Überschriften und "
           "Inhaltsverzeichnis."),
    "fr": ("Les {count} diagrammes d'échecs comportent la position écrite pièce "
           "par pièce, de sorte que le livre peut être lu intégralement sans "
           "les voir. La navigation se fait par titres et table des matières."),
}

_SUMMARY_PARTIAL = {
    "en": ("{described} of {count} chess diagrams carry the position written "
           "out piece by piece. The rest need to be seen."),
    "pt": ("{described} de {count} diagramas de xadrez trazem a posição escrita "
           "peça a peça. Os demais precisam ser vistos."),
    "es": ("{described} de {count} diagramas de ajedrez incluyen la posición "
           "escrita pieza por pieza. Los demás necesitan ser vistos."),
    "de": ("{described} von {count} Schachdiagrammen enthalten die Stellung "
           "ausgeschrieben. Die übrigen müssen gesehen werden."),
    "fr": ("{described} des {count} diagrammes comportent la position écrite. "
           "Les autres doivent être vus."),
}

_SUMMARY_NO_DIAGRAMS = {
    "en": "This book is text throughout. Navigation is by headings and table of "
          "contents.",
    "pt": "Este livro é todo texto. A navegação é por títulos e sumário.",
    "es": "Este libro es todo texto. La navegación es por encabezados y tabla de "
          "contenidos.",
    "de": "Dieses Buch besteht durchgehend aus Text. Navigation über "
          "Überschriften und Inhaltsverzeichnis.",
    "fr": "Ce livre est entièrement textuel. La navigation se fait par titres et "
          "table des matières.",
}


@dataclass
class BookFile:
    """One file destined for the book, with its place in the package."""

    href: str  # relative to the OPF, e.g. "Text/game_001.xhtml"
    data: str | bytes
    media_type: str = ""
    in_spine: bool = False
    properties: str = ""

    def __post_init__(self) -> None:
        if not self.media_type:
            self.media_type = media_type_for(self.href)

    @property
    def manifest_id(self) -> str:
        """A manifest id derived from the href, unique because hrefs are."""
        return "x" + _ID_SAFE_RE.sub("_", self.href)


def media_type_for(href: str) -> str:
    """Guess a media type from a file extension, defaulting to octet-stream."""
    lowered = href.lower()
    for suffix, media in _MEDIA_TYPES.items():
        if lowered.endswith(suffix):
            return media
    return "application/octet-stream"


@dataclass
class EpubBuilder:
    """Collects files and emits a complete EPUB 3 directory tree.

    Produces the flat mapping of ``book path -> bytes`` that Sigil's input
    plugin interface wants from ``addotherfile``. Writing a zip is somebody
    else's job.
    """

    title: str = "Untitled"
    author: str = ""
    language: str = "en"
    identifier: str = ""
    files: list[BookFile] = field(default_factory=list)

    #: How many diagrams the book has, and how many of them carry a written
    #: description. Filled in by :meth:`audit_diagrams` from the documents the
    #: builder is about to ship, not passed in: the accessibility metadata has
    #: to describe the book that exists. A build that claims a blind reader can
    #: read all of it, and ships one diagram with no alt text, has told that
    #: reader something they only discover on the page where it matters.
    diagram_count: int = 0
    described_diagram_count: int = 0

    def add(
        self,
        href: str,
        data: str | bytes,
        *,
        media_type: str = "",
        in_spine: bool = False,
        properties: str = "",
    ) -> BookFile:
        """Add a file. Adding the same href twice replaces the earlier one."""
        entry = BookFile(href, data, media_type, in_spine, properties)
        self.files = [f for f in self.files if f.href != href]
        self.files.append(entry)
        return entry

    def build(self) -> dict[str, bytes]:
        """Return the whole book as ``book path -> bytes``.

        ``mimetype``, ``META-INF/container.xml``, the package document and the
        navigation document are generated here; everything else was added by
        the caller.
        """
        self.add("nav.xhtml", self._nav_document(), properties="nav")
        self.audit_diagrams()

        out: dict[str, bytes] = {
            "mimetype": b"application/epub+zip",
            "META-INF/container.xml": CONTAINER_XML.encode("utf-8"),
            "OEBPS/content.opf": self._package_document().encode("utf-8"),
        }
        for entry in self.files:
            payload = (
                entry.data.encode("utf-8")
                if isinstance(entry.data, str)
                else entry.data
            )
            out[f"OEBPS/{entry.href}"] = payload
        return out

    # -- Generated documents ------------------------------------------------

    def audit_diagrams(self) -> tuple[int, int]:
        """Count the diagrams in the documents, and how many are described.

        Measured from the markup rather than counted as it is emitted. A
        renderer that stopped writing alt text would still increment a counter;
        it cannot fool a scan of what came out.

        A diagram counts as described when it carries either an ``alt`` (the
        SVG and raster modes put the position there) or an ``aria-label`` (the
        chess-font mode, where the board *is* text and the label is what stops
        a screen reader reading the glyphs out as gibberish).

        The caption is excluded before that test. It carries the side-to-move
        marker, which has an ``aria-label`` of its own, and counting it made
        every figure describe itself -- so this scan said yes to books it had
        never really looked at.
        """
        total = 0
        described = 0
        for entry in self.files:
            if not entry.href.endswith((".xhtml", ".html")):
                continue
            text = (
                entry.data if isinstance(entry.data, str)
                else entry.data.decode("utf-8", errors="replace")
            )
            for figure in _FIGURE_RE.finditer(text):
                total += 1
                if _DESCRIBED_RE.search(_CAPTION_RE.sub("", figure.group())):
                    described += 1

        self.diagram_count = total
        self.described_diagram_count = described
        return total, described

    def _accessibility_metadata(self) -> str:
        """The EPUB Accessibility 1.1 properties, derived from the build.

        A reading system's accessibility filter reads these; a book that does
        not carry them is a book a non-sighted reader never finds, however good
        its alt text is. The vocabulary is schema.org, which is what EPUB 3.3
        and the ONIX-facing catalogues expect.

        ``accessModeSufficient`` is the claim that matters: "textual" says a
        reader who cannot see the diagrams can still read the whole book. That
        is true of a chess book **only** when every diagram carries the
        position in words, so it is emitted only when the build put one on
        every diagram. Where it did not, the book declares that sight is needed
        too -- which is worse to publish and better than a false claim.
        """
        described = (
            self.diagram_count > 0
            and self.described_diagram_count >= self.diagram_count
        )

        lines = [
            '    <meta property="schema:accessMode">textual</meta>',
            '    <meta property="schema:accessMode">visual</meta>',
        ]
        if described or self.diagram_count == 0:
            lines.append(
                '    <meta property="schema:accessModeSufficient">textual</meta>'
            )
        lines.append(
            '    <meta property="schema:accessModeSufficient">textual,visual</meta>'
        )

        features = ["tableOfContents", "readingOrder", "structuralNavigation"]
        if self.described_diagram_count > 0:
            # longDescription rather than alternativeText alone: what a diagram
            # carries is the whole position piece by piece, not a label.
            features += ["alternativeText", "longDescription"]
        lines += [
            f'    <meta property="schema:accessibilityFeature">{name}</meta>'
            for name in features
        ]

        lines.append(
            '    <meta property="schema:accessibilityHazard">none</meta>'
        )
        lines.append(
            '    <meta property="schema:accessibilitySummary">'
            f"{xml_escape(self._accessibility_summary(described))}</meta>"
        )
        return "\n".join(lines) + "\n"

    def _accessibility_summary(self, described: bool) -> str:
        """The sentence a catalogue shows. In the book's language."""
        if self.diagram_count == 0:
            return _SUMMARY_NO_DIAGRAMS.get(
                self.language[:2], _SUMMARY_NO_DIAGRAMS["en"]
            )
        table = _SUMMARY_DESCRIBED if described else _SUMMARY_PARTIAL
        text = table.get(self.language[:2], table["en"])
        if described:
            return text.format(count=self.diagram_count)
        return text.format(
            described=self.described_diagram_count, count=self.diagram_count
        )

    def _package_document(self) -> str:
        # A UUID5 of the title: deterministic, so a rebuild does not change the
        # book's identity, and a structurally valid UUID, which epubcheck
        # insists on once the value claims the urn:uuid scheme.
        generated = uuid.uuid5(uuid.NAMESPACE_URL, f"chessbook:{self.title}")
        identifier = self.identifier or f"urn:uuid:{generated}"
        creator = (
            f'    <dc:creator>{xml_escape(self.author)}</dc:creator>\n'
            if self.author
            else ""
        )
        manifest = "\n".join(
            f'    <item id="{f.manifest_id}" href="{xml_escape(f.href)}" '
            f'media-type="{f.media_type}"'
            + (f' properties="{f.properties}"' if f.properties else "")
            + "/>"
            for f in self.files
        )
        spine = "\n".join(
            f'    <itemref idref="{f.manifest_id}"/>'
            for f in self.files
            if f.in_spine
        )
        return (
            '<?xml version="1.0" encoding="UTF-8"?>\n'
            '<package xmlns="http://www.idpf.org/2007/opf" version="3.0" '
            'unique-identifier="pub-id">\n'
            '  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">\n'
            f'    <dc:identifier id="pub-id">{xml_escape(identifier)}</dc:identifier>\n'
            f"    <dc:title>{xml_escape(self.title)}</dc:title>\n"
            f"    <dc:language>{xml_escape(self.language)}</dc:language>\n"
            f"{creator}"
            '    <meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>\n'
            f"{self._accessibility_metadata()}"
            "  </metadata>\n"
            "  <manifest>\n"
            f"{manifest}\n"
            "  </manifest>\n"
            "  <spine>\n"
            f"{spine}\n"
            "  </spine>\n"
            "</package>\n"
        )

    def _nav_document(self) -> str:
        entries = "\n".join(
            f'      <li><a href="{xml_escape(f.href)}">'
            f"{xml_escape(_title_of(f))}</a></li>"
            for f in self.files
            if f.in_spine
        )
        return (
            '<?xml version="1.0" encoding="UTF-8"?>\n'
            '<!DOCTYPE html>\n'
            '<html xmlns="http://www.w3.org/1999/xhtml" '
            'xmlns:epub="http://www.idpf.org/2007/ops" '
            f'lang="{xml_escape(self.language)}" '
            f'xml:lang="{xml_escape(self.language)}">\n'
            "  <head>\n"
            f"    <title>{xml_escape(self.title)}</title>\n"
            '    <meta charset="utf-8"/>\n'
            "  </head>\n"
            "  <body>\n"
            '    <nav epub:type="toc" id="toc">\n'
            "      <h1>Contents</h1>\n"
            "      <ol>\n"
            f"{entries}\n"
            "      </ol>\n"
            "    </nav>\n"
            "  </body>\n"
            "</html>\n"
        )


_TITLE_RE = re.compile(r"<title>(.*?)</title>", re.S)


def _title_of(entry: BookFile) -> str:
    """Pull a navigation label out of a document's own <title>."""
    if isinstance(entry.data, str):
        match = _TITLE_RE.search(entry.data)
        if match:
            # Already escaped in the document; the nav escapes it again.
            return html.unescape(match.group(1).strip())
    return entry.href


def comment_html(text: str, render: Callable[[str], str] = xml_escape) -> str:
    """One ``<p class="cb-comment">`` per paragraph of *text*.

    Comments come out of :func:`sigil_chess.core.pgn.clean_comment` with their
    paragraph breaks kept as ``"\\n\\n"``; printing the whole thing in one
    ``<p>`` would fold a preface back into a single block. *render* turns one
    paragraph into markup; see :func:`sigil_chess.layout.prose.prose_renderer`.
    """
    from sigil_chess.core.pgn import comment_paragraphs

    return "\n".join(
        f'<p class="cb-comment">{render(part)}</p>' for part in comment_paragraphs(text)
    )


def write_epub(files: dict[str, bytes], target: str | Path) -> Path:
    """Write a built file map as a standards-compliant EPUB archive.

    ``mimetype`` must be the first archive member and must be stored without
    compression. Keeping that rule here gives every builder the same package
    writer instead of maintaining subtly different ZIP implementations.
    """
    if "mimetype" not in files:
        raise ValueError("the EPUB file map must contain mimetype")

    destination = Path(target)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(destination, "w") as archive:
        archive.writestr("mimetype", files["mimetype"], zipfile.ZIP_STORED)
        for href, data in sorted(files.items()):
            if href != "mimetype":
                archive.writestr(href, data, zipfile.ZIP_DEFLATED)
    return destination
