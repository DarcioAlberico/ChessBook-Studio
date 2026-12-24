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
#ifndef DIAGRAMOCRDIALOG_H
#define DIAGRAMOCRDIALOG_H

#include <QDialog>
#include <QJsonObject>
#include <QRect>
#include <QString>
#include <QStringList>

class BoardWidget;
class ImageRegionSelector;
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QPushButton;
class QRadioButton;

/**
 * Review a position read out of a picture, and correct it.
 *
 * chessbook/SPEC.md section 6.4 sets the rule this dialog exists to keep:
 * recognition is assisted, not automatic. The recogniser is good enough to do
 * ninety-nine per cent of the work and not good enough to be trusted with the
 * last one, and a wrong diagram in a published book is worse than no diagram,
 * so nothing reaches the book without a person having seen it.
 *
 * Three things follow from that and none of them are decoration:
 *
 *  - the squares the recogniser was unsure about are marked in amber, so the
 *    reviewer looks at the two squares in doubt rather than proof-reading
 *    sixty-four;
 *  - the board is editable, so a wrong square is fixed by clicking it rather
 *    than by retyping a FEN;
 *  - the fields that were not in the picture at all -- side to move, castling,
 *    and often which way round the board is -- are labelled as inferred. See
 *    section 6.3: a guess presented as a reading is the failure mode this
 *    whole module is built to avoid.
 *
 * The rectangle over the source image is the escape hatch. Board detection
 * fails on things a person settles instantly, like two diagrams printed side
 * by side, and without a way to say "the board is *here*" a failed detection
 * would be a dead end.
 */
class DiagramOCRDialog : public QDialog
{
    Q_OBJECT

public:
    /**
     * @param imagePath Where the picture is on disk. Sigil keeps the book
     *                  unpacked, so a book image is a real file.
     * @param caption   The text printed beside the diagram, when the caller
     *                  has it. It is the only place side to move is ever
     *                  actually written down.
     */
    explicit DiagramOCRDialog(const QString &imagePath,
                              const QString &caption = QString(),
                              QWidget *parent = nullptr);

    /** The position as reviewed and accepted, as a full FEN. */
    QString fen() const;

    /** Only an image the book uses can be replaced in it. Offered by default. */
    void offerReplacement(bool offered);

    /** Whether the reviewer asked for the raster image to be replaced. */
    bool replacesImage() const;

    /** The image this dialog was opened on. */
    QString imagePath() const { return m_imagePath; }

    /**
     * Read an image without any interface.
     *
     * Shared with the batch dialog so that one reading is defined in one
     * place: what a batch reports and what this dialog opens with can never
     * be two different answers.
     */
    static QJsonObject Read(const QString &imagePath,
                            const QString &caption,
                            const QString &orientation,
                            const QRect &region = QRect());

private slots:
    /** Re-read the image, honouring the rectangle and orientation chosen. */
    void Reread();

    void OnRegionChanged(const QRect &region);
    void OnBoardEdited(const QString &fen);
    void OnFenEdited();
    void OnSideToMoveChosen();
    void OnCastlingChanged();

private:
    void BuildUi();
    void ConnectSignals();

    /** Put a reading on screen: board, marks, FEN, and how each field arose. */
    void Show(const QJsonObject &detection);

    /** Rebuild the FEN field and the board from the current choices. */
    void Refresh();

    /** Set the side-to-move and castling controls without a refresh. */
    void ShowSideAndCastling(const QString &side, const QString &castling);

    /** Assemble the FEN from the placement plus the fields below the board. */
    QString ComposeFen() const;

    /** Say plainly which fields were guessed rather than read. */
    void UpdateProvenance(const QJsonObject &detection);

    QString m_imagePath;
    QString m_caption;

    ImageRegionSelector *m_source;
    BoardWidget *m_board;

    QLabel *m_summary;
    QLabel *m_provenance;
    QLabel *m_warnings;
    QLineEdit *m_fenField;
    QComboBox *m_orientation;

    QRadioButton *m_whiteToMove;
    QRadioButton *m_blackToMove;
    QCheckBox *m_castleWhiteKing;
    QCheckBox *m_castleWhiteQueen;
    QCheckBox *m_castleBlackKing;
    QCheckBox *m_castleBlackQueen;
    QCheckBox *m_replaceImage;
    QPushButton *m_insert = nullptr;

    /** The placement as last read or edited; the fields below are separate. */
    QString m_placement;
    QStringList m_uncertain;

    /** Set while the board and the FEN field are updating each other. */
    bool m_syncing = false;
};

#endif // DIAGRAMOCRDIALOG_H
