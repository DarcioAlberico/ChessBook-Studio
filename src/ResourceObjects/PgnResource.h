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
#ifndef PGNRESOURCE_H
#define PGNRESOURCE_H

#include "ResourceObjects/TextResource.h"

/**
 * A PGN file carried inside the book: the games the chapters were built from.
 *
 * Editable text, like MiscTextResource, and it could have been one. It is a
 * type of its own for two reasons the roadmap called out in Phase 0:
 *
 *  - the Book Browser groups by Resource::ResourceType, not by media-type
 *    group, so a `Chess` folder needs a type to dispatch on;
 *  - a `.pgn` opens in PgnTab, which is a text editor with a board beside it,
 *    and TabManager also dispatches on type.
 *
 * `.fen` and `.epd` stay MiscTextResource. They are a line of text with no
 * structure worth a tab of its own, and they appear under Misc.
 */
class PgnResource : public TextResource
{
    Q_OBJECT

public:
    PgnResource(const QString &mainfolder, const QString &fullfilepath,
                QObject *parent = NULL);

    // inherited
    virtual ResourceType Type() const;
};

#endif // PGNRESOURCE_H
