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

#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QRadioButton>
#include <QSplitter>
#include <QVBoxLayout>

#include "Chess/BoardWidget.h"
#include "Chess/DiagramOCRDialog.h"
#include "Chess/ImageRegionSelector.h"
#include "EmbedPython/ChessRoutines.h"

/** Squares scoring below this in the core are the ones marked amber. */
static const double CONFIDENT = 0.75;


DiagramOCRDialog::DiagramOCRDialog(const QString &imagePath,
                                   const QString &caption,
                                   QWidget *parent)
    : QDialog(parent),
      m_imagePath(imagePath),
      m_caption(caption)
{
    setWindowTitle(tr("Read Diagram"));
    setModal(true);
    BuildUi();
    ConnectSignals();

    QImage image(imagePath);
    m_source->setImage(image);
    if (image.isNull()) {
        m_summary->setText(tr("This image could not be opened."));
        return;
    }
    Reread();
}


// --------------------------------------------------------------------------
// Building
// --------------------------------------------------------------------------

void DiagramOCRDialog::BuildUi()
{
    m_source = new ImageRegionSelector(this);
    m_board = new BoardWidget(this);
    // Setup rather than Play: the reviewer is correcting a reading, not
    // playing a game, and the position being corrected is frequently illegal
    // on the way to being right.
    m_board->setMode(BoardWidget::Mode::Setup);
    m_board->setCoordinatesVisible(true);

    QSplitter *panes = new QSplitter(Qt::Horizontal, this);
    panes->addWidget(m_source);
    panes->addWidget(m_board);
    panes->setStretchFactor(0, 1);
    panes->setStretchFactor(1, 1);

    m_summary = new QLabel(this);
    m_summary->setWordWrap(true);
    m_provenance = new QLabel(this);
    m_provenance->setWordWrap(true);
    m_warnings = new QLabel(this);
    m_warnings->setWordWrap(true);
    m_warnings->setVisible(false);

    m_fenField = new QLineEdit(this);
    m_fenField->setToolTip(tr("The position as read. Editable."));

    m_orientation = new QComboBox(this);
    m_orientation->addItem(tr("Detect automatically"), QStringLiteral("auto"));
    m_orientation->addItem(tr("White at the bottom"), QStringLiteral("white"));
    m_orientation->addItem(tr("Black at the bottom"), QStringLiteral("black"));

    m_whiteToMove = new QRadioButton(tr("White"), this);
    m_blackToMove = new QRadioButton(tr("Black"), this);
    m_whiteToMove->setChecked(true);
    QHBoxLayout *sideRow = new QHBoxLayout();
    sideRow->addWidget(m_whiteToMove);
    sideRow->addWidget(m_blackToMove);
    sideRow->addStretch();

    m_castleWhiteKing = new QCheckBox(tr("K"), this);
    m_castleWhiteQueen = new QCheckBox(tr("Q"), this);
    m_castleBlackKing = new QCheckBox(tr("k"), this);
    m_castleBlackQueen = new QCheckBox(tr("q"), this);
    QHBoxLayout *castleRow = new QHBoxLayout();
    castleRow->addWidget(m_castleWhiteKing);
    castleRow->addWidget(m_castleWhiteQueen);
    castleRow->addWidget(m_castleBlackKing);
    castleRow->addWidget(m_castleBlackQueen);
    castleRow->addStretch();

    QFormLayout *fields = new QFormLayout();
    fields->addRow(tr("Orientation:"), m_orientation);
    fields->addRow(tr("FEN:"), m_fenField);
    fields->addRow(tr("Side to move:"), sideRow);
    fields->addRow(tr("Castling:"), castleRow);

    m_replaceImage = new QCheckBox(
        tr("Replace the image with a vector diagram"), this);
    m_replaceImage->setChecked(true);
    m_replaceImage->setToolTip(
        tr("Typically shrinks the file by 60 to 90 per cent, and the diagram "
           "stays sharp at any size."));

    QDialogButtonBox *buttons = new QDialogButtonBox(
        QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    m_insert = buttons->button(QDialogButtonBox::Ok);
    m_insert->setText(tr("Insert Diagram"));
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);

    QVBoxLayout *layout = new QVBoxLayout(this);
    layout->addWidget(panes, 1);
    layout->addWidget(m_summary);
    layout->addWidget(m_provenance);
    layout->addWidget(m_warnings);
    layout->addLayout(fields);
    layout->addWidget(m_replaceImage);
    layout->addWidget(buttons);

    resize(880, 640);
}


void DiagramOCRDialog::ConnectSignals()
{
    connect(m_source, &ImageRegionSelector::regionChanged,
            this, &DiagramOCRDialog::OnRegionChanged);
    connect(m_orientation, &QComboBox::currentIndexChanged,
            this, &DiagramOCRDialog::Reread);
    connect(m_board, &BoardWidget::positionChanged,
            this, &DiagramOCRDialog::OnBoardEdited);
    connect(m_fenField, &QLineEdit::editingFinished,
            this, &DiagramOCRDialog::OnFenEdited);
    connect(m_whiteToMove, &QRadioButton::toggled,
            this, &DiagramOCRDialog::OnSideToMoveChosen);

    for (QCheckBox *box : {m_castleWhiteKing, m_castleWhiteQueen,
                           m_castleBlackKing, m_castleBlackQueen}) {
        connect(box, &QCheckBox::toggled, this, &DiagramOCRDialog::OnCastlingChanged);
    }
}


// --------------------------------------------------------------------------
// Reading
// --------------------------------------------------------------------------

QJsonObject DiagramOCRDialog::Read(const QString &imagePath,
                                   const QString &caption,
                                   const QString &orientation,
                                   const QRect &region)
{
    QJsonObject request;
    request["path"] = imagePath;
    request["caption"] = caption;
    request["orientation"] = orientation.isEmpty() ? QStringLiteral("auto")
                                                   : orientation;
    if (region.isValid()) {
        QJsonObject box;
        box["top"] = region.top();
        box["left"] = region.left();
        box["height"] = region.height();
        box["width"] = region.width();
        request["region"] = box;
    }

    ChessRoutines routines;
    const QString reply = routines.ReadDiagramInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        QJsonObject failed;
        failed["ok"] = false;
        failed["warnings"] = QJsonArray{ChessRoutines::ReplyError(reply)};
        return failed;
    }
    return ChessRoutines::ReplyObject(reply).value("detection").toObject();
}


void DiagramOCRDialog::Reread()
{
    if (m_source->image().isNull()) {
        return;
    }

    QRect region = m_source->region();
    // A rectangle covering the whole image is not a choice the user made, so
    // it is not sent: the core's own board detection is better than being told
    // "the board is somewhere in this picture".
    if (region == QRect(QPoint(0, 0), m_source->image().size())) {
        region = QRect();
    }

    QApplication::setOverrideCursor(Qt::WaitCursor);
    const QJsonObject detection = Read(
        m_imagePath, m_caption,
        m_orientation->currentData().toString(), region);
    QApplication::restoreOverrideCursor();

    Show(detection);
}


void DiagramOCRDialog::Show(const QJsonObject &detection)
{
    m_uncertain.clear();
    const QJsonArray squares = detection.value("squares").toArray();
    for (const QJsonValue &value : squares) {
        const QJsonObject square = value.toObject();
        if (square.value("confidence").toDouble() < CONFIDENT) {
            m_uncertain << square.value("square").toString();
        }
    }

    if (!detection.value("ok").toBool()) {
        m_summary->setText(
            tr("No board was found in this image. Draw a rectangle around the "
               "board to read it."));
        m_provenance->clear();
        m_placement.clear();
    } else {
        m_placement = detection.value("placement").toString();

        const QString orientation = detection.value("orientation").toString();
        m_summary->setText(
            tr("Read as %1 with %2 at the bottom, %3 per cent confident.")
                .arg(detection.value("template_set").toString())
                .arg(orientation == QLatin1String("black") ? tr("Black") : tr("White"))
                .arg(qRound(detection.value("confidence").toDouble() * 100)));

        ShowSideAndCastling(detection.value("side_to_move").toString(),
                            detection.value("castling").toString());

        // Show the rectangle the reading was actually taken from, so that a
        // wrong crop is visible as a wrong crop rather than as a wrong
        // position with no explanation.
        const QJsonObject box = detection.value("board_box").toObject();
        if (!box.isEmpty()) {
            m_source->setRegion(QRect(box.value("left").toInt(),
                                      box.value("top").toInt(),
                                      box.value("width").toInt(),
                                      box.value("height").toInt()));
        }
    }

    UpdateProvenance(detection);

    const QJsonArray warnings = detection.value("warnings").toArray();
    QStringList lines;
    for (const QJsonValue &value : warnings) {
        lines << value.toString();
    }
    const QJsonArray repaired = detection.value("repaired").toArray();
    for (const QJsonValue &value : repaired) {
        lines << tr("Corrected to make the position legal — %1")
                     .arg(value.toString());
    }
    m_warnings->setVisible(!lines.isEmpty());
    m_warnings->setText(lines.join(QStringLiteral("\n")));

    Refresh();
}


void DiagramOCRDialog::UpdateProvenance(const QJsonObject &detection)
{
    // Section 6.3 in one sentence: never let a guess look like a reading. The
    // placement came out of the picture; whether anything else did depends on
    // what the picture and its caption happened to contain, and the reviewer
    // is told which is which rather than left to assume.
    QStringList read;
    QStringList guessed;

    const QString orientationSource =
        detection.value("orientation_source").toString();
    if (orientationSource == QLatin1String("coordinates")) {
        read << tr("which way round it is (from the coordinates)");
    } else if (orientationSource == QLatin1String("given")) {
        read << tr("which way round it is (you said)");
    } else {
        guessed << tr("which way round it is");
    }

    if (detection.value("side_to_move_source").toString() == QLatin1String("caption")) {
        read << tr("side to move (from \"%1\")")
                    .arg(detection.value("side_to_move_evidence").toString());
    } else {
        guessed << tr("side to move");
    }
    guessed << tr("castling rights");

    QStringList parts;
    if (!read.isEmpty()) {
        parts << tr("Read: %1.").arg(read.join(QStringLiteral(", ")));
    }
    if (!guessed.isEmpty()) {
        parts << tr("Guessed, check these: %1.").arg(guessed.join(QStringLiteral(", ")));
    }
    if (!m_uncertain.isEmpty()) {
        parts << tr("%n square(s) marked in amber were not certain.",
                    "", m_uncertain.count());
    }
    m_provenance->setText(parts.join(QStringLiteral(" ")));
}


// --------------------------------------------------------------------------
// Keeping the pieces in step
// --------------------------------------------------------------------------

void DiagramOCRDialog::ShowSideAndCastling(const QString &side, const QString &castling)
{
    m_syncing = true;
    m_whiteToMove->setChecked(side != QLatin1String("b"));
    m_blackToMove->setChecked(!m_whiteToMove->isChecked());
    m_castleWhiteKing->setChecked(castling.contains(QLatin1Char('K')));
    m_castleWhiteQueen->setChecked(castling.contains(QLatin1Char('Q')));
    m_castleBlackKing->setChecked(castling.contains(QLatin1Char('k')));
    m_castleBlackQueen->setChecked(castling.contains(QLatin1Char('q')));
    m_syncing = false;
}


QString DiagramOCRDialog::ComposeFen() const
{
    QString castling;
    if (m_castleWhiteKing->isChecked()) castling += QLatin1Char('K');
    if (m_castleWhiteQueen->isChecked()) castling += QLatin1Char('Q');
    if (m_castleBlackKing->isChecked()) castling += QLatin1Char('k');
    if (m_castleBlackQueen->isChecked()) castling += QLatin1Char('q');
    if (castling.isEmpty()) {
        castling = QStringLiteral("-");
    }

    return QStringLiteral("%1 %2 %3 - 0 1")
        .arg(m_placement,
             m_whiteToMove->isChecked() ? QStringLiteral("w") : QStringLiteral("b"),
             castling);
}


void DiagramOCRDialog::Refresh()
{
    if (m_syncing) {
        return;
    }
    m_syncing = true;
    // Nothing read means nothing to insert, until the reviewer sets a position
    // up on the empty board or types one.
    m_insert->setEnabled(!m_placement.isEmpty());
    if (m_placement.isEmpty()) {
        m_fenField->clear();
        m_board->clearBoard();
    } else {
        const QString composed = ComposeFen();
        m_fenField->setText(composed);
        m_board->setFen(composed);
    }
    m_board->setUncertainSquares(m_uncertain);
    m_syncing = false;
}


void DiagramOCRDialog::OnRegionChanged(const QRect &region)
{
    Q_UNUSED(region)
    Reread();
}


void DiagramOCRDialog::OnBoardEdited(const QString &fen)
{
    if (m_syncing) {
        return;
    }
    const QString placement = fen.section(QLatin1Char(' '), 0, 0);
    if (placement == m_placement) {
        return;
    }
    m_placement = placement;
    // A square the reviewer has just set is no longer in doubt, whatever the
    // recogniser thought of it, and leaving the amber on would be telling them
    // to check their own answer.
    m_uncertain.clear();
    Refresh();
}


void DiagramOCRDialog::OnFenEdited()
{
    if (m_syncing) {
        return;
    }
    const QString typed = m_fenField->text().trimmed();
    if (typed.isEmpty()) {
        return;
    }
    m_syncing = true;
    const bool accepted = m_board->setFen(typed);
    m_syncing = false;
    if (!accepted) {
        // setFen leaves the board alone on a bad FEN, so put the field back
        // rather than leaving the two showing different positions.
        Refresh();
        return;
    }
    // From the board, which has the core's complete spelling: what was typed
    // may have left the side or the castling rights out.
    const QString accepted_fen = m_board->fen();
    m_placement = accepted_fen.section(QLatin1Char(' '), 0, 0);
    ShowSideAndCastling(accepted_fen.section(QLatin1Char(' '), 1, 1),
                        accepted_fen.section(QLatin1Char(' '), 2, 2));
    m_uncertain.clear();
    Refresh();
}


void DiagramOCRDialog::OnSideToMoveChosen()
{
    Refresh();
}


void DiagramOCRDialog::OnCastlingChanged()
{
    Refresh();
}


// --------------------------------------------------------------------------
// Results
// --------------------------------------------------------------------------

QString DiagramOCRDialog::fen() const
{
    return ComposeFen();
}


void DiagramOCRDialog::offerReplacement(bool offered)
{
    m_replaceImage->setVisible(offered);
    m_replaceImage->setChecked(offered);
}


bool DiagramOCRDialog::replacesImage() const
{
    return m_replaceImage->isChecked();
}
