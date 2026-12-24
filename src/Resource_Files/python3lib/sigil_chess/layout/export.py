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

import base64
import re
from xml.sax.saxutils import escape as xml_escape

__all__ = ["count_sections", "html_folder", "printable_html", "single_file_html"]

#: Where a printable bundle puts its images, relative to the document.
IMAGE_DIR = "Images"

#: Where the OPF says the reading order is.
_ITEMREF_RE = re.compile(r'<itemref\s+idref="([^"]+)"')
_ITEM_RE = re.compile(r'<item\s+id="([^"]+)"\s+href="([^"]+)"')

#: The body of an XHTML document, without its wrapper.
_BODY_RE = re.compile(r"<body[^>]*>(.*?)</body>", re.S | re.I)

#: An image reference in a chapter, as the markup contract writes them.
_IMG_SRC_RE = re.compile(r'(<img\b[^>]*\bsrc=")([^"]+)(")', re.I)

#: A link to another document of the book, with the place in it.
_DOCUMENT_LINK_RE = re.compile(r'(<a\b[^>]*\bhref=")([^"#:]+)#([^"]+")')

#: A font the stylesheet loads from the book.
_CSS_FONT_RE = re.compile(r'url\("\.\./(Fonts/[^"]+)"\)')

#: Print rules the EPUB does not need and a page does.
#:
#: The templates already say `page-break-inside: avoid` on a game header and on
#: a diagram; what a page adds is a margin and somewhere to put the page number.
#: Kept here rather than in each template so that adding a template does not
#: mean remembering to make it printable.
PRINT_CSS = """
@page {
  size: A4;
  margin: 18mm 16mm 20mm 16mm;
}
@media print {
  body        { font-size: 10.5pt; }
  .cb-game    { page-break-inside: auto; }
  .cb-chapter { page-break-before: always; }
  .cb-chapter:first-of-type { page-break-before: avoid; }
  a           { color: inherit; text-decoration: none; }
}
"""


def _spine_order(opf: str) -> list[str]:
    """The hrefs of the documents in reading order, from the package document."""
    by_id = dict(_ITEM_RE.findall(opf))
    return [by_id[ref] for ref in _ITEMREF_RE.findall(opf) if ref in by_id]


def count_sections(files: dict[str, bytes]) -> int:
    """How many documents the reading order actually found.

    An assembled book with no sections is not an empty string -- it is a valid
    HTML document with a head, a title and nothing to read. A caller that only
    checks for an empty string writes that file out and hands the user a blank
    page, so the count is reported separately and the caller refuses on zero.
    """
    opf = _decode(files.get("OEBPS/content.opf", b""))
    return sum(1 for href in _spine_order(opf) if f"OEBPS/{href}" in files)


def _decode(payload: bytes | str) -> str:
    return payload if isinstance(payload, str) else payload.decode("utf-8", "replace")


def _data_uri(payload: bytes | str, media_type: str) -> str:
    raw = payload.encode("utf-8") if isinstance(payload, str) else payload
    return f"data:{media_type};base64,{base64.b64encode(raw).decode('ascii')}"


def _media_type_for(href: str) -> str:
    lowered = href.lower()
    if lowered.endswith(".svg"):
        return "image/svg+xml"
    if lowered.endswith(".png"):
        return "image/png"
    if lowered.endswith((".jpg", ".jpeg")):
        return "image/jpeg"
    if lowered.endswith(".gif"):
        return "image/gif"
    return "application/octet-stream"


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
    html, _ = _assemble(
        files, title=title, language=language,
        include_print_css=include_print_css, inline_images=True,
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
    return _assemble(
        files, title=title, language=language,
        include_print_css=True, inline_images=False,
    )


def _assemble(
    files: dict[str, bytes],
    *,
    title: str,
    language: str,
    include_print_css: bool,
    inline_images: bool,
) -> tuple[str, dict[str, bytes]]:
    """Build the document once, either way. Returns the HTML and the images
    it referenced, which is empty when they were inlined."""
    opf = _decode(files.get("OEBPS/content.opf", b""))
    order = _spine_order(opf)

    styles = "\n".join(
        _decode(payload)
        for name, payload in files.items()
        if name.endswith(".css")
    )
    if include_print_css:
        styles += PRINT_CSS

    # href as the OPF writes it -> the key in the file map.
    assets = {
        name.split("OEBPS/", 1)[-1]: payload
        for name, payload in files.items()
        if not name.endswith((".xhtml", ".css", ".opf", ".ncx"))
    }

    used: dict[str, bytes] = {}

    def font_url(match: re.Match) -> str:
        key = match.group(1)
        payload = assets.get(key)
        if payload is None:
            return match.group(0)
        if inline_images:
            media = "font/otf" if key.endswith(".otf") else "font/ttf"
            return f'url("{_data_uri(payload, media)}")'
        used[key] = payload
        return f'url("{key}")'

    styles = _CSS_FONT_RE.sub(font_url, styles)

    documents = {href.rsplit("/", 1)[-1] for href in order}

    def local_link(match: re.Match) -> str:
        head, path, fragment = match.groups()
        if path.rsplit("/", 1)[-1] not in documents:
            return match.group(0)
        return f"{head}#{fragment}"

    sections: list[str] = []
    for href in order:
        payload = files.get(f"OEBPS/{href}")
        if payload is None:
            continue
        body = _BODY_RE.search(_decode(payload))
        if not body:
            continue
        section = _rewrite_images(body.group(1), assets, used, inline=inline_images)
        sections.append(_DOCUMENT_LINK_RE.sub(local_link, section))

    heading = f"<h1 class=\"cb-book-title\">{xml_escape(title)}</h1>" if title else ""
    html = (
        "<!DOCTYPE html>\n"
        f'<html lang="{xml_escape(language)}">\n'
        "<head>\n"
        '<meta charset="utf-8"/>\n'
        '<meta name="viewport" content="width=device-width, initial-scale=1"/>\n'
        f"<title>{xml_escape(title)}</title>\n"
        f"<style>\n{styles}\n</style>\n"
        "</head>\n"
        "<body>\n"
        f"{heading}\n"
        + "\n".join(sections)
        + "\n</body>\n</html>\n"
    )
    return html, used


def _rewrite_images(
    body: str,
    assets: dict[str, bytes],
    used: dict[str, bytes],
    *,
    inline: bool,
) -> str:
    """Point every ``src`` at a data URI or at a file beside the document."""

    def replace(match: re.Match) -> str:
        head, src, tail = match.groups()
        # "../Images/dg_1234.svg" as written from Text/, and the map is keyed
        # from the OPF's directory.
        key = src.replace("../", "")
        payload = assets.get(key)
        if payload is None:
            return match.group(0)
        if inline:
            return head + _data_uri(payload, _media_type_for(key)) + tail
        # Flattened into one folder: the document is one file now, so the
        # depth the EPUB had is gone and "../Images/x.svg" would climb out of
        # the folder we are about to write.
        relative = f"{IMAGE_DIR}/{key.rsplit('/', 1)[-1]}"
        used[relative] = payload
        return head + relative + tail

    return _IMG_SRC_RE.sub(replace, body)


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
    out: dict[str, bytes] = {}
    for name, payload in files.items():
        if name in ("mimetype", "META-INF/container.xml"):
            continue
        if name.endswith((".opf", ".ncx")):
            continue
        relative = name.split("OEBPS/", 1)[-1]
        if relative == "nav.xhtml":
            relative = "index.html"
        out[relative] = payload if isinstance(payload, bytes) else payload.encode("utf-8")

    # The print rules, so a folder prints as well as the single file does.
    for name in list(out):
        if name.endswith(".css"):
            out[name] = out[name] + PRINT_CSS.encode("utf-8")

    if "index.html" in out:
        out["index.html"] = _retitle_index(
            _decode(out["index.html"]), title, language
        ).encode("utf-8")
    return out


def _retitle_index(html: str, title: str, language: str) -> str:
    """Give the navigation document the book's title, since it is now the door."""
    if title:
        html = re.sub(r"<title>.*?</title>", f"<title>{xml_escape(title)}</title>",
                      html, count=1, flags=re.S)
    return html.replace("<html", f'<html lang="{xml_escape(language)}"', 1) \
        if "lang=" not in html[:200] else html
