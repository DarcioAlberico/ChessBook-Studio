"""Phase 7 — the book as something other than an EPUB.

One assembler feeds both outputs: the single HTML file somebody saves and the
document the PDF is printed from are the same bytes. These tests are mostly
about that file being genuinely self-contained, because the thing that makes a
"save as HTML" useless is a file that only works in the folder it was made in.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
from pathlib import Path

import pytest

from sigil_chess.core.pgn import read_pgn_file
from sigil_chess.layout import html_folder, single_file_html
from sigil_chess.layout.book import BookSpec, build

CORPUS = Path(__file__).parent / "corpus" / "pgn"


@pytest.fixture(scope="module")
def built():
    games = read_pgn_file(CORPUS / "01_simple.pgn").games
    return build(games, BookSpec(
        title="Sample", language="pt", template="flowing",
        indexes=["games"], auto_diagram_every=4,
    ))


# --------------------------------------------------------------------------
# The single file
# --------------------------------------------------------------------------


def test_nothing_is_left_to_fetch(built):
    """The whole point. A file that reaches for a folder is not portable."""
    html = single_file_html(built.files, title="Sample", language="pt")
    assert "../Images/" not in html
    assert "<link" not in html
    assert re.search(r'src="data:image/svg\+xml;base64,', html)


def test_the_stylesheet_is_inlined(built):
    html = single_file_html(built.files, title="Sample", language="pt")
    assert "<style>" in html
    assert ".cb-mainline" in html


def test_the_diagrams_keep_their_descriptions(built):
    """Inlining the SVG would save bytes and throw away the alt text, which for
    a chess book is the whole position written out and the only access a
    screen-reader user has."""
    html = single_file_html(built.files, title="Sample", language="pt")
    for figure in re.finditer(r"<figure[^>]*cb-diagram.*?</figure>", html, re.S):
        alt = re.search(r'alt="([^"]*)"', figure.group())
        assert alt is not None
        assert "White:" in alt.group(1)


def test_the_reading_order_is_the_spine_and_not_the_file_names(built):
    """A book assembled in file-name order is a book with its chapters
    shuffled, and index_ sorts before chapter_."""
    html = single_file_html(built.files, title="Sample", language="pt")
    game = html.index("cb-game")
    index = html.index("cb-index")
    assert game < index


def test_the_title_and_language_reach_the_document(built):
    html = single_file_html(built.files, title="A Siciliana", language="pt")
    assert '<html lang="pt"' in html
    assert "<title>A Siciliana</title>" in html
    assert "A Siciliana" in html


def test_print_rules_are_there_and_can_be_left_out(built):
    with_rules = single_file_html(built.files, title="S")
    without = single_file_html(built.files, title="S", include_print_css=False)
    assert "@page" in with_rules
    assert "@page" not in without


def test_a_book_with_no_reading_order_assembles_to_nothing_readable(built):
    """No spine, no reading order. Guessing one would silently reorder a book.

    The document is still valid HTML -- head, title, no content -- which is why
    ``count_sections`` is reported separately: a caller that only tested for an
    empty string would write that out and call it a saved book.
    """
    from sigil_chess.layout import count_sections

    without_opf = {k: v for k, v in built.files.items() if not k.endswith(".opf")}
    html = single_file_html(without_opf, title="S")
    assert "<body>" in html
    assert '<section class="cb-game' not in html
    assert count_sections(without_opf) == 0
    assert count_sections(built.files) > 0


# --------------------------------------------------------------------------
# The folder
# --------------------------------------------------------------------------


def test_the_folder_drops_the_epub_packaging(built):
    out = html_folder(built.files, title="Sample", language="pt")
    assert "mimetype" not in out
    assert not any(name.endswith((".opf", ".ncx")) for name in out)
    assert not any(name.startswith("META-INF") for name in out)
    assert not any(name.startswith("OEBPS/") for name in out)


def test_the_navigation_becomes_the_front_door(built):
    out = html_folder(built.files, title="Sample", language="pt")
    assert "index.html" in out
    assert "nav.xhtml" not in out
    assert b"Sample" in out["index.html"]


def test_the_relative_links_still_work(built):
    """Chapters reach the styles and images the same way inside the EPUB and
    outside it, so the tree needs no rewriting."""
    out = html_folder(built.files, title="Sample", language="pt")
    chapter = next(
        payload.decode("utf-8") for name, payload in out.items()
        if name.startswith("Text/") and b"cb-game" in payload
    )
    for href in re.findall(r'(?:src|href)="([^"]+)"', chapter):
        if href.startswith(("http", "#", "data:")):
            continue
        resolved = str(Path("Text") / href).replace("\\", "/")
        resolved = str(Path(resolved).resolve().relative_to(Path().resolve())) \
            if False else resolved
        # "../Styles/x.css" from Text/ is "Styles/x.css" in the folder.
        assert href.replace("../", "") in out, href


def test_the_folder_prints_as_well_as_the_file_does(built):
    out = html_folder(built.files, title="Sample", language="pt")
    css = next(payload for name, payload in out.items() if name.endswith(".css"))
    assert b"@page" in css


# --------------------------------------------------------------------------
# The printable bundle, which the PDF is made from
# --------------------------------------------------------------------------


def test_the_printable_bundle_leaves_the_images_as_files(built):
    """Not a preference -- a measurement.

    Printing a 99-game book to PDF from the single-file version, 10.8 MB with
    491 diagrams as data: URIs, took over ten minutes in the browser engine.
    The same book with the images beside the document took eighteen seconds.
    A data: URI is decoded inline while the document is parsed, and half a
    thousand of them turn one parse into half a thousand.
    """
    from sigil_chess.layout import printable_html

    html, images = printable_html(built.files, title="Sample", language="pt")
    assert images, "the bundle carried no images"
    assert "data:image" not in html
    for name in images:
        assert f'src="{name}"' in html


def test_the_printable_paths_do_not_climb_out_of_the_folder(built):
    """The document is one file now, so the depth the EPUB had is gone and
    "../Images/x.svg" would point above the folder about to be written."""
    from sigil_chess.layout import printable_html

    html, images = printable_html(built.files, title="Sample")
    assert "../" not in html
    assert all(not name.startswith(("/", "..")) for name in images)


def test_both_bundles_lay_out_the_same_document(built):
    """Same pages either way: only where the images live differs."""
    import re as _re

    from sigil_chess.layout import printable_html

    inline = single_file_html(built.files, title="Sample", language="pt")
    printable, _ = printable_html(built.files, title="Sample", language="pt")

    strip = lambda text: _re.sub(r'src="[^"]*"', 'src=""', text)  # noqa: E731
    assert strip(inline) == strip(printable)


def test_the_saved_file_still_inlines_everything(built):
    """The single file is what somebody saves, and it has to work alone."""
    html = single_file_html(built.files, title="Sample")
    assert "data:image" in html


@pytest.mark.parametrize("name, media", [
    ("a.png", "image/png"), ("a.JPG", "image/jpeg"), ("a.jpeg", "image/jpeg"),
    ("a.gif", "image/gif"), ("a.webp", "application/octet-stream"),
])
def test_an_authors_picture_is_inlined_as_what_it_is(built, name, media):
    files = dict(built.files)
    chapter = next(path for path in sorted(files) if path.endswith("chapter_001.xhtml"))
    text = files[chapter] if isinstance(files[chapter], str) else files[chapter].decode("utf-8")
    files[chapter] = text.replace("</body>", f'<img src="../Images/{name}" alt=""/></body>')
    files[f"OEBPS/Images/{name}"] = b"picture"
    assert f'src="data:{media};base64,cGljdHVyZQ=="' in single_file_html(files, title="T")
