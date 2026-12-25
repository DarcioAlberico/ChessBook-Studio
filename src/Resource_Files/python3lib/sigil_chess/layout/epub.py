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

import zipfile
from dataclasses import asdict, dataclass, field
from pathlib import Path

from sigil_chess._core import call
from sigil_chess.render.xmltext import xml_escape

__all__ = ["BookFile", "EpubBuilder", "write_epub", "xml_escape"]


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
        return call("layout.manifest_id", {"href": self.href})


def media_type_for(href: str) -> str:
    """Guess a media type from a file extension, defaulting to octet-stream."""
    return call("layout.media_type_for", {"href": href})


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
        book = call("layout.build_epub", asdict(self))
        self.diagram_count, self.described_diagram_count = book["diagrams"]
        return book["files"]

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
        counts = call("layout.audit_diagrams", {"files": [asdict(file) for file in self.files]})
        self.diagram_count, self.described_diagram_count = counts
        return tuple(counts)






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
