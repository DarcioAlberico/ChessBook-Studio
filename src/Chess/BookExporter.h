/************************************************************************
**
**  Copyright (C) 2026 ChessBook Studio contributors
**
**  This file is part of ChessBook Studio, based on Sigil.
**
**  This program is free software: you can redistribute it and/or modify
**  it under the terms of the GNU General Public License as published by
**  the Free Software Foundation, either version 3 of the License, or
**  (at your option) any later version.
**
**  This program is distributed in the hope that it will be useful,
**  but WITHOUT ANY WARRANTY; without even the implied warranty of
**  MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
**  GNU General Public License for more details.
**
**  You should have received a copy of the GNU General Public License
**  along with this program.  If not, see <http://www.gnu.org/licenses/>.
**
*************************************************************************/

#pragma once
#ifndef BOOKEXPORTER_H
#define BOOKEXPORTER_H

#include <QObject>
#include <QString>

class Book;

/**
 * The open book as one HTML file, a folder of HTML, or a PDF.
 *
 * All three come from the **same** assembled document. The PDF is made by
 * loading the single-file HTML into the browser engine the preview already
 * uses and printing it, so the file a user saves and the file the PDF was made
 * from are the same bytes.
 *
 * The alternative -- a second layout engine that paginates independently -- is
 * how a project ends up with a PDF whose variations are roman and an EPUB
 * whose variations are italic, and nobody able to say which one is the book.
 *
 * **Not prepress.** chessbook/SPEC.md section 13 puts PDF/X and CMYK out of
 * scope for 1.0 and this does not change that: the output is RGB, with no
 * bleed, no crop marks and no colour profile. It is a PDF for reading on a
 * screen and printing at home. A printer who needs PDF/X will say PDF/X.
 */
class BookExporter : public QObject
{
    Q_OBJECT

public:
    explicit BookExporter(QObject *parent = nullptr);
    ~BookExporter() override;

    /** Write the book as one self-contained HTML file. */
    bool exportHtmlFile(Book *book, const QString &path, QString *error);

    /** Write the book as a folder of HTML, with the EPUB packaging removed. */
    bool exportHtmlFolder(Book *book, const QString &folder, QString *error);

    /**
     * Write the book as a PDF.
     *
     * Runs a nested event loop while the page loads and prints: the engine's
     * work is asynchronous and the caller is a menu action that has to know
     * whether the file was written. Blocks for a few seconds on a large book.
     */
    bool exportPdf(Book *book, const QString &path, QString *error);

    /** Write *content* whole, or leave what was at *path* as it was. */
    static bool writeWhole(const QString &path, const QByteArray &content);

private:
    /**
     * Ask the core to assemble the book.
     *
     * @param mode  "single" or "folder"
     * @return the reply object, or an empty one with *error* set.
     */
    QString assemble(Book *book, const QString &mode, QString *error);

    /** The book's files as the bridge wants them: text where it can be, base64 where not. */
    QString requestFor(Book *book, const QString &mode) const;
};

#endif // BOOKEXPORTER_H
