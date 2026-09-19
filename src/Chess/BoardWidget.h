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
#ifndef BOARDWIDGET_H
#define BOARDWIDGET_H

#include <QColor>
#include <QHash>
#include <QPoint>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

class QPaintEvent;
class QMouseEvent;
class QResizeEvent;

/**
 * An interactive chessboard.
 *
 * This widget owns pixels and mouse events and knows no chess. Whether a move
 * is legal, whether it promotes, whether the game is over -- every one of
 * those questions goes to the Python core through ChessRoutines. That is
 * deliberate: a board that implemented its own rules would be a second
 * implementation, and the one that decided what a book says would not be the
 * one the author was looking at.
 *
 * Pieces are drawn from the same vector set the SVG renderer uses, so a
 * position on screen and the same position in the finished book are the same
 * drawing. A separate on-screen piece set would mean an author choosing a
 * diagram they had never actually seen.
 */
class BoardWidget : public QWidget
{
    Q_OBJECT

public:
    /** What a click does. */
    enum class Mode {
        Play,   ///< Drag a piece to play a legal move.
        Setup,  ///< Place and remove pieces freely; legality is advisory.
        View    ///< Read-only.
    };

    explicit BoardWidget(QWidget *parent = nullptr);

    /** The position currently shown, always as a full FEN. */
    QString fen() const { return m_fen; }

    /**
     * Show a position.
     *
     * A FEN that will not parse leaves the board unchanged and returns false,
     * rather than clearing to an empty board: a typo in a data-fen attribute
     * should not silently wipe what the author was looking at.
     */
    bool setFen(const QString &fen);

    Mode mode() const { return m_mode; }
    void setMode(Mode mode);

    /** ``white`` draws rank 1 at the bottom. */
    bool isFlipped() const { return m_flipped; }

    /** Squares drawn with the highlight colour, e.g. the last move. */
    void setHighlights(const QStringList &squares);

    /**
     * Squares the recogniser was not sure about, drawn in amber.
     *
     * Separate from the highlights because it means something different and
     * the two appear together: DiagramOCR shows a read position where some
     * squares are guesses, and a reviewer has to be able to see which at a
     * glance without reading a list of square names. See SPEC section 6.4.
     */
    void setUncertainSquares(const QStringList &squares);
    QStringList uncertainSquares() const { return m_uncertain; }

    /**
     * Arrows drawn over the board, as ``"e2e4"`` or ``"e2e4:#c00"``.
     * These are the ``[%cal ...]`` markers a PGN comment can carry.
     */
    void setArrows(const QStringList &arrows);

    /** Draw file and rank labels along the edges. */
    void setCoordinatesVisible(bool visible);
    bool coordinatesVisible() const { return m_coordinates; }

    QSize sizeHint() const override;
    QSize minimumSizeHint() const override;

public slots:
    void flip();
    void setFlipped(bool flipped);
    void clearBoard();
    void resetToStartPosition();

    /** Copy the current FEN to the clipboard. */
    void copyFen();

    /** Read a FEN from the clipboard. Returns false if it will not parse. */
    bool pasteFen();

signals:
    /**
     * A legal move was played on the board.
     *
     * @param san    the move in English SAN
     * @param uci    the move as ``e2e4`` or ``e7e8q``
     * @param fen    the position after it
     */
    void movePlayed(const QString &san, const QString &uci, const QString &fen);

    /** The position changed for any reason, including setup edits. */
    void positionChanged(const QString &fen);

    /** A square was clicked. Emitted in every mode, before any move is made. */
    void squareClicked(const QString &square);

    /** Something the user should see -- an illegal drop, a bad paste. */
    void statusMessage(const QString &message);

signals:
    /**
     * The keyboard cursor landed on a square.
     *
     * Carries what is there in words, because a keyboard user who cannot see
     * the board has no other way to know. The dock puts it in the status bar,
     * where a screen reader reads it.
     */
    void squareAnnounced(const QString &description);

protected:
    void paintEvent(QPaintEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void resizeEvent(QResizeEvent *event) override;
    void contextMenuEvent(QContextMenuEvent *event) override;

    /**
     * Drive the board from the keyboard.
     *
     * Arrows move a cursor square, Space or Enter picks a piece up and puts it
     * down, Escape cancels. Two presses rather than a drag, because a drag is
     * not a thing a keyboard can do -- and because it is also how a shaky hand
     * or a trackpad user would rather move a piece.
     *
     * The board was focusable from the start and did nothing with the focus,
     * so a keyboard user could tab to it and be stuck. Phase 7.
     */
    void keyPressEvent(QKeyEvent *event) override;
    void focusInEvent(QFocusEvent *event) override;

private:
    // -- Geometry ----------------------------------------------------------

    /** Side of one square in pixels. */
    int squareSize() const;

    /** Top-left of the board inside the widget, centred and square. */
    QPoint boardOrigin() const;

    /** The square under a widget-space point, or an empty string. */
    QString squareAt(const QPoint &point) const;

    /** Top-left pixel of a named square. */
    QPoint squareTopLeft(const QString &square) const;

    /** File and rank of a square name, honouring the flip. */
    bool squareToGrid(const QString &square, int *column, int *row) const;

    // -- Painting ----------------------------------------------------------

    void paintSquares(QPainter &painter);
    void paintCoordinates(QPainter &painter);
    void paintPieces(QPainter &painter);
    void paintDragged(QPainter &painter);
    void paintArrows(QPainter &painter);
    void paintCheckIndicator(QPainter &painter);

    /** The keyboard cursor's ring, and the picked-up square's outline. */
    void paintKeyboardCursor(QPainter &painter);

    /** Draw one piece, scaled to fit *rect*. */
    void paintPiece(QPainter &painter, const QRect &rect, const QString &symbol);

    // -- Chess, all of it delegated ---------------------------------------

    /** Refresh the piece map and game state from the core. */
    void reloadPosition();

    /** Ask the core where a piece may go, for the drag highlight. */
    void loadDestinations(const QString &square);

    /** Try to play a drag. Handles the promotion round trip. */
    void attemptMove(const QString &from, const QString &to);

    /** Put up the promotion chooser. Returns "" if the user cancelled. */
    QString askPromotion(const QString &to) const;

    /** Rebuild the FEN from the piece map after a setup edit. */
    void commitSetupEdit();

    // -- Keyboard ----------------------------------------------------------

    /** Move the cursor by *files* and *ranks*, in board terms, not screen. */
    void moveCursor(int files, int ranks);

    /** Pick up or put down at the cursor. */
    void activateCursor();

    /** Say what is on *square*, for the status bar and the screen reader. */
    QString describeSquare(const QString &square) const;

    /** Refresh the accessible description and announce the cursor square. */
    void announceCursor();

    // -- Setup mode --------------------------------------------------------

    void showSetupMenuFor(const QString &square, const QPoint &globalPos);

    // -- State -------------------------------------------------------------

    QString m_fen;
    Mode m_mode = Mode::Play;
    bool m_flipped = false;
    bool m_coordinates = true;

    /** Square name to piece symbol, e.g. ``{"e1": "K"}``. */
    QHash<QString, QString> m_pieces;

    QString m_sideToMove = QStringLiteral("w");
    bool m_check = false;
    QString m_kingSquare;

    QStringList m_highlights;
    QStringList m_uncertain;
    QStringList m_arrows;

    /** The drag in progress, if any. */
    QString m_dragFrom;
    QString m_dragPiece;
    QPoint m_dragPos;
    bool m_dragging = false;
    QStringList m_destinations;

    /**
     * The keyboard cursor, as a square name. Empty until the board is given
     * focus by keyboard, so a mouse user never sees a ring they did not ask
     * for.
     */
    QString m_cursor;

    /** The square picked up by keyboard, waiting to be put down. */
    QString m_keyHeld;

    // -- Appearance --------------------------------------------------------

    QColor m_lightSquare;
    QColor m_darkSquare;
    QColor m_highlightColour;
    QColor m_uncertainColour;
    QColor m_destinationColour;
    QColor m_checkColour;

    /** Pick square colours that work in the active palette. */
    void applyPalette();
};

#endif // BOARDWIDGET_H
