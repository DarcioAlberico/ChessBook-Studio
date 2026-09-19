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
#ifndef IMPORTPGN_H
#define IMPORTPGN_H

#include <QJsonObject>
#include <QString>

#include "Importers/ImportEPUB.h"

/**
 * Opens a `.pgn` as a book: File > Open, or a PGN dropped on the window.
 *
 * The chess core already turns games into a complete EPUB tree -- chapters,
 * diagrams, indexes, package document and all. So this importer does not
 * assemble a book: it generates one where the unzip would have put one, and
 * lets ImportEPUB read it back in. Everything downstream of extraction --
 * locating the OPF, reading the manifest, building the spine, well-formedness
 * checks, the NAV -- is upstream Sigil's, already correct, and stays that way
 * when it changes.
 *
 * Import settings come from the caller when there is one. The import wizard
 * sets a template, a notation language and a chapter rule; File > Open has
 * nobody to ask and uses the defaults.
 */
class ImportPGN : public ImportEPUB
{
public:
    explicit ImportPGN(const QString &fullfilepath);

    /**
     * The book spec to build with, as `chess/project.json` writes it.
     *
     * Set before GetBook(). An empty object means "the core's defaults", which
     * is what opening a PGN with no wizard in front of it should do.
     */
    void SetBookSpec(const QJsonObject &spec) { m_Spec = spec; }

    /**
     * Build only these games, by their index in the file.
     *
     * Empty means all of them. This is how the wizard's filters reach the
     * build without sending the games back across the bridge.
     */
    void SetSelectedGames(const QList<int> &indexes) { m_Selected = indexes; }

    /** What the build reported: counts, warnings, reused games. */
    QJsonObject BuildReport() const { return m_Report; }

protected:
    /**
     * Reads the PGN, builds the book, and writes it where ImportEPUB expects
     * to find an extracted one.
     */
    void ExtractContainer() override;

private:
    /** Parse the PGN. Throws EPUBLoadParseError if nothing readable is in it. */
    QJsonArray ReadGames();

    /** Build a book from *games* and write the result into the book folder. */
    void BuildInto(const QJsonArray &games);

    /** A title for a file nobody titled: the Event tag, else the filename. */
    QString DeriveTitle(const QJsonArray &games) const;

    QJsonObject m_Spec;
    QList<int> m_Selected;
    QJsonObject m_Report;
};

#endif // IMPORTPGN_H
