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
#ifndef PGNHIGHLIGHTER_H
#define PGNHIGHLIGHTER_H

#include <QtGui/QSyntaxHighlighter>

#include "Misc/SettingsStore.h"

/**
 * Syntax highlighting for PGN, the format chess games are written in.
 *
 * Modelled on JSONHighlighter and CSSHighlighter: hand-written scanning
 * rather than a regular-expression table, because PGN's brace comments nest
 * across lines and a per-line regex cannot see that.
 *
 * What it colours, and why each one earns its colour:
 *
 *   [Event "Wijk aan Zee"]   the tag pair section -- name and value apart, so
 *                            a value that swallowed its closing quote is
 *                            visible as the rest of the file turning into a
 *                            string
 *   12. Nf3 { a comment }    move numbers dim, comments in the comment colour,
 *                            so movetext reads as movetext
 *   $14 (12. Bc4 e5)         NAGs and variations, the two things an author
 *                            most often mismatches
 *   1-0                      the result, which terminates a game: colouring it
 *                            makes a missing terminator obvious at a glance
 *
 * Illegal moves are *not* flagged here. A highlighter runs per block with no
 * board to play them on, and guessing would paint half a correct game red.
 * That check belongs to the validator -- see chessbook/SPEC.md section 8.1.
 */
class PgnHighlighter : public QSyntaxHighlighter
{
    Q_OBJECT

public:
    explicit PgnHighlighter(QObject *parent);

    void do_rehighlight();

protected:
    void highlightBlock(const QString &text);

private:
    /** A `{ ... }` comment from `start`; returns where it ended or the length. */
    int HighlightBraceComment(const QString &text, int start);

    /** A `[Tag "value"]` pair; returns the index just past it. */
    int HighlightTagPair(const QString &text, int start);

    /** A move number, SAN move, NAG or result starting at `start`. */
    int HighlightToken(const QString &text, int start);

    SettingsStore::CodeViewAppearance m_codeViewAppearance;
};

#endif // PGNHIGHLIGHTER_H
