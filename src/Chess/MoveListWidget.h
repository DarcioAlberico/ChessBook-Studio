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
#ifndef MOVELISTWIDGET_H
#define MOVELISTWIDGET_H

#include <QJsonObject>
#include <QString>
#include <QTreeWidget>
#include <QVector>

class QKeyEvent;
class QTreeWidgetItem;

/**
 * The move tree of one game, with collapsible variations.
 *
 * Like the board, this widget holds no chess logic. It renders a serialized
 * game, and every restructuring -- promote a variation, demote the main line,
 * delete a sub-line -- goes to sigil_chess.core.edit through ChessRoutines.
 * Tree surgery is exactly the sort of code that silently loses a variation,
 * and there it is covered by tests rather than by a reader noticing.
 *
 * A move is addressed by a **path**: alternating move index and variation
 * index, so ``[3, 0, 1]`` is the second move of the first variation hanging
 * off the fourth move of the main line. Paths are recomputed after every edit
 * because promoting a variation renumbers everything below it.
 */
class MoveListWidget : public QTreeWidget
{
    Q_OBJECT

public:
    explicit MoveListWidget(QWidget *parent = nullptr);

    /** Show a serialized game. Selection resets to the start of the game. */
    void setGame(const QJsonObject &game);

    /** The game as it now stands, edits included. */
    QJsonObject game() const { return m_game; }

    /** The path of the selected move, empty when nothing is selected. */
    QVector<int> selectedPath() const;

    /** The position after the selected move, or the starting position. */
    QString selectedFen() const;

    /** Select the move a path addresses. Does nothing if it does not exist. */
    void selectPath(const QVector<int> &path);

    /**
     * Select whichever move ends at *fen*.
     *
     * This is the board-to-list half of the synchronisation. A position can
     * occur more than once in a game, so the first in reading order wins --
     * guessing which repetition the user meant would be worse than a
     * predictable rule they can override by clicking.
     */
    bool selectFen(const QString &fen);

public slots:
    void goToStart();
    void goToEnd();
    void goToPrevious();
    void goToNext();

    /** Make the selected variation the main line at its branch point. */
    void promoteSelection();

    /** Push the selected line down into a variation. */
    void demoteSelection();

    /** Delete the variation the selection sits in. */
    void deleteSelectedVariation();

    /** Truncate the line at the selection. */
    void truncateAtSelection();

signals:
    /** The selection moved. Carries the position after that move. */
    void positionSelected(const QString &fen);

    /** The tree was restructured. The dock writes the game back from here. */
    void gameEdited(const QJsonObject &game);

    /** Something the user should see. */
    void statusMessage(const QString &message);

protected:
    void keyPressEvent(QKeyEvent *event) override;
    void contextMenuEvent(QContextMenuEvent *event) override;

private slots:
    void onSelectionChanged();

private:
    /** Rebuild the tree from m_game. */
    void rebuild();

    /** Add one line of moves under *parent*, returning the last item added. */
    void appendLine(QTreeWidgetItem *parent, const QJsonArray &moves,
                    const QVector<int> &prefix, int depth);

    /** The text a book would print for one move, e.g. ``12...Nf6!?``. */
    QString labelFor(const QJsonObject &move, bool forceNumber) const;

    /** Find the item whose path matches, or nullptr. */
    QTreeWidgetItem *itemForPath(const QVector<int> &path) const;

    /** Depth-first walk collecting every item, in reading order. */
    void collectItems(QTreeWidgetItem *parent, QList<QTreeWidgetItem *> &into) const;

    /** Run an edit operation through the bridge and adopt the result. */
    void applyEdit(const QString &operation);

    QJsonObject m_game;
    QString m_startFen;

    /** Guards against selection changes emitted while rebuilding. */
    bool m_rebuilding = false;
};

#endif // MOVELISTWIDGET_H
