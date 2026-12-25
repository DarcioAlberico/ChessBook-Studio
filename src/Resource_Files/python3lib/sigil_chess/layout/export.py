"""The book as something other than an EPUB: one HTML file, or a folder.

Both come from the *same* assembled document, and that is the point. A PDF is
produced by loading the single-file HTML into the browser engine the preview
already uses and printing it; so the file somebody saves and the file the PDF
is made from are the same bytes, and a PDF that disagrees with the HTML is not
a thing that can happen.

The alternative -- a second typesetter that lays out pages independently -- is
how a project ends up with a PDF whose variations are roman and an EPUB whose
variations are italic, and nobody can say which is the book.

What this is not
----------------
Not prepress. chessbook/SPEC.md section 13 puts PDF/X and CMYK out of scope for
1.0, and nothing here changes that: the output is RGB, with no bleed, no crop
marks and no colour profile. It is a PDF for reading on a screen and printing
at home, which is what somebody asking to "save as PDF" almost always means.
A printer who needs PDF/X will say PDF/X.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from sigil_chess._core import call

__all__ = ["count_sections", "html_folder", "printable_html", "single_file_html"]


def count_sections(files: dict[str, bytes]) -> int:
    """How many documents the reading order actually found.

    An assembled book with no sections is not an empty string -- it is a valid
    HTML document with a head, a title and nothing to read. A caller that only
    checks for an empty string writes that file out and hands the user a blank
    page, so the count is reported separately and the caller refuses on zero.
    """
    return call("layout.count_sections", {"files": files})


def single_file_html(
    files: dict[str, bytes],
    *,
    title: str = "",
    language: str = "en",
    include_print_css: bool = True,
) -> str:
    """The whole book as one self-contained HTML document.

    Every stylesheet is inlined and every image becomes a ``data:`` URI, so the
    result is one file that can be mailed, opened offline, or handed to
    somebody with no instructions. Nothing is fetched.

    Images stay ``<img>`` rather than being inlined as ``<svg>`` elements: an
    ``<img>`` keeps its ``alt``, and for a chess book the ``alt`` is the whole
    position written out. Inlining the SVG would save bytes and throw away the
    only access a screen-reader user has to the diagram.

    **Not the right input for printing.** See :func:`printable_html`.
    """
    html, _ = call(
        "layout.assemble",
        {
            "files": files,
            "title": title,
            "language": language,
            "include_print_css": include_print_css,
            "inline": True,
        },
    )
    return html


def printable_html(
    files: dict[str, bytes],
    *,
    title: str = "",
    language: str = "en",
) -> tuple[str, dict[str, bytes]]:
    """The same document, with the images left as files beside it.

    Returns the HTML and ``{relative path: bytes}`` for the caller to write
    into the same folder.

    This exists because of a measurement, not a preference. Printing a
    99-game book to PDF from the single-file version -- 10.8 MB, 491 diagrams
    as ``data:`` URIs -- took **over ten minutes** in the browser engine. The
    same book with the images as files beside the document took **18
    seconds**. Thirty times, for the same pages.

    A ``data:`` URI has to be decoded inline while the document is parsed, and
    half a thousand of them turns one parse into half a thousand. A file can be
    fetched, cached and decoded once. The single-file version is still the
    right thing to *save* -- it is one file and it works anywhere -- and the
    wrong thing to hand a layout engine.
    """
    html, images = call(
        "layout.assemble",
        {
            "files": files,
            "title": title,
            "language": language,
            "include_print_css": True,
            "inline": False,
        },
    )
    return html, images


def html_folder(
    files: dict[str, bytes],
    *,
    title: str = "",
    language: str = "en",
) -> dict[str, bytes]:
    """The book as a plain folder of HTML, with the EPUB packaging removed.

    For somebody who wants to put the book on a website, or read it without a
    reader. The relative links already work -- the chapters reach the styles
    and images the same way inside the EPUB and outside it -- so this is mostly
    a matter of dropping ``OEBPS/`` and giving the navigation an ``index.html``.
    """
    return call(
        "layout.html_folder", {"files": files, "title": title, "language": language}
    )
