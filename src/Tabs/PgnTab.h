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
#ifndef PGNTAB_H
#define PGNTAB_H

#include <QString>
#include <QTimer>

#include "MiscEditors/ClipEditorModel.h"
#include "Tabs/TextTab.h"
#include "ViewEditors/CodeViewEditor.h"

class BoardWidget;
class PgnResource;
class QLabel;

/**
 * A `.pgn` inside the book, open for editing with a board alongside.
 *
 * The board follows the caret: put the cursor after `24. Nxe6` and that is the
 * position you see. That makes proof-reading a game something you do by
 * arrowing through it, which is the point of editing PGN inside the editor
 * instead of in a text editor next to a chess program.
 *
 * The position is computed by replaying the game from its start every time the
 * caret lands somewhere new. Replaying is O(moves) in python-chess and a long
 * game is a few hundred plies, so it costs less than the round trip that
 * carries it -- and it is the only way to be right about a caret that just
 * jumped backwards past a variation.
 *
 * The replay is debounced rather than run on each keystroke, because typing a
 * move produces a sequence of illegal prefixes (`N`, `Nx`, `Nxe`) and asking
 * the core about every one of them would report errors for text the author is
 * still in the middle of writing.
 */
class PgnTab : public TextTab
{
    Q_OBJECT

public:
    PgnTab(PgnResource *resource, int line_to_scroll_to = -1,
           int position_to_scroll_to = -1, QWidget *parent = 0);

    /** The board's current position, for whoever asks -- the diagram dialog. */
    QString fen() const;

    /**
     * The whole text of the game the caret is in, headers included.
     *
     * Distinct from what the board uses, which stops at the caret because it
     * only has to know the position reached so far. Engine analysis wants the
     * game as the author wrote it, to the end.
     *
     * @param start   receives where the game begins in the document
     * @param length  receives how long it is, so a caller that edits the game
     *                can put its replacement back in the same place
     */
    QString currentGameText(int *start = nullptr, int *length = nullptr) const;

    /** Replace the run of text at @a start with @a text, as one undoable edit. */
    void replaceRange(int start, int length, const QString &text);

signals:
    /** The caret moved onto a new position; the chess dock should follow. */
    void ChessPositionChanged(const QString &fen);

private slots:
    /** The caret moved: schedule a replay. */
    void ScheduleReplay();

    /** Replay the game up to the caret and put the result on the board. */
    void Replay();

private:
    void BuildBoardPanel();

    /**
     * The text of the game the caret is in, from its first tag line up to the
     * caret, with the caret's offset into that slice written to
     * `relative_offset`.
     *
     * Only this slice crosses the bridge. See the implementation for why the
     * whole file must not.
     */
    QString CurrentGameSlice(int *relative_offset) const;

    /** True when the `[` at `index` opens a game's tag section. */
    static bool IsGameStart(const QString &text, int index);

    BoardWidget *m_board;
    QLabel *m_caption;
    QTimer *m_replayTimer;

    /** The last position pushed to the board, so an unchanged one is free. */
    QString m_lastFen;

    /**
     * Caret offset and document revision at the last replay. A caret that did
     * not move over text that did not change cannot have found a new position,
     * and the timer fires more often than either actually happens.
     */
    int m_lastOffset;
    int m_lastRevision;
};

#endif // PGNTAB_H
