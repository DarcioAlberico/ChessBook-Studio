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
#ifndef CHESSDOCK_H
#define CHESSDOCK_H

#include <QDockWidget>
#include <QJsonObject>
#include <QString>

class BoardWidget;
class EnginePanel;
class MoveListWidget;
class QLabel;
class QLineEdit;
class QToolButton;

/**
 * The chess pane: a board, the move tree, and the controls between them.
 *
 * Modelled on TableOfContents and PreviewWindow, the other two docks that
 * follow the editor's selection, so it docks and tabs alongside them without
 * feeling like a different application.
 *
 * The dock is the only place the board and the move list know about each
 * other. Keeping the wiring here rather than between the widgets means either
 * one can be reused -- the diagram dialog wants a board and no move list --
 * without dragging the other along.
 */
class ChessDock : public QDockWidget
{
    Q_OBJECT

public:
    explicit ChessDock(QWidget *parent = nullptr);

    BoardWidget *board() const { return m_board; }
    MoveListWidget *moveList() const { return m_moveList; }
    EnginePanel *enginePanel() const { return m_engine; }

    /**
     * Show or hide the engine half.
     *
     * Hidden is the default and stays that way on a machine with no engine
     * installed: chessbook/ROADMAP.md Phase 6 asks for the feature to be
     * absent rather than present and broken.
     */
    void setEngineAvailable(bool available);

    /** The position currently on the board. */
    QString fen() const;

    /** The game being shown, edits included. */
    QJsonObject game() const;

public slots:
    /** Show a serialized game and select its first move. */
    void setGame(const QJsonObject &game);

    /** Show a position without a game around it. */
    void setFen(const QString &fen);

    /** Follow a position the editor selected, without echoing back. */
    void syncToFen(const QString &fen);

    void flipBoard();
    void toggleSetupMode(bool enabled);
    void copyFen();
    void pasteFen();

signals:
    /**
     * The user picked a position and the editor should follow.
     *
     * Distinct from a position arriving through syncToFen, which must not
     * bounce back: two widgets that each move the other on every change chase
     * each other around the document.
     */
    void positionActivated(const QString &fen);

    /** A move was played on the board. */
    void movePlayed(const QString &san, const QString &uci, const QString &fen);

    /** The move tree was restructured. */
    void gameEdited(const QJsonObject &game);

    /** Show this in the status bar. */
    void statusMessage(const QString &message);

private slots:
    void onBoardPositionChanged(const QString &fen);
    void onMoveSelected(const QString &fen);
    void onMovePlayed(const QString &san, const QString &uci, const QString &fen);
    void onFenEdited();

private:
    void setupUi();
    void connectSignals();

    /** Update the FEN field and the caption without re-entering. */
    void refreshReadout(const QString &fen);

    BoardWidget *m_board = nullptr;
    MoveListWidget *m_moveList = nullptr;
    EnginePanel *m_engine = nullptr;
    QLineEdit *m_fenField = nullptr;
    QLabel *m_caption = nullptr;
    QToolButton *m_setupButton = nullptr;

    /**
     * Set while a change is being propagated, so the board updating the list
     * does not make the list update the board.
     */
    bool m_syncing = false;
};

#endif // CHESSDOCK_H
