"""Writes a small book to try the program with: try_book.py FILE

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

import sys
import zipfile

CONTAINER = """<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
<rootfiles><rootfile full-path="OEBPS/content.opf"
media-type="application/oebps-package+xml"/></rootfiles></container>"""

PACKAGE = """<?xml version="1.0" encoding="utf-8"?>
<package version="3.0" unique-identifier="id" xmlns="http://www.idpf.org/2007/opf">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:identifier id="id">urn:uuid:7d0c8a3e-6d0d-4b57-9a39-2f8d1f3f5c11</dc:identifier>
<dc:title>Livro</dc:title><dc:language>pt-BR</dc:language></metadata>
<manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
<item id="s" href="s.css" media-type="text/css"/></manifest>
<spine><itemref idref="a"/></spine></package>"""

CHAPTER = """<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Livro</title>
<link rel="stylesheet" href="s.css"/></head>
<body><h1>Capítulo 1</h1><p>As brancas jogam <b>1. e4</b> e tomam o centro. ♔♕♖♗♘♙</p>
</body></html>"""

with zipfile.ZipFile(sys.argv[1], "w") as book:
    book.writestr("mimetype", "application/epub+zip")
    book.writestr("META-INF/container.xml", CONTAINER)
    book.writestr("OEBPS/content.opf", PACKAGE)
    book.writestr("OEBPS/a.xhtml", CHAPTER)
    book.writestr("OEBPS/s.css", "h1{color:#a00} b{color:#06c}")
