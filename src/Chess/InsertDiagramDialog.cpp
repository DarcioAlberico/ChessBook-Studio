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
#include <QClipboard>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDoubleSpinBox>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QPainter>
#include <QPixmap>
#include <QKeyEvent>
#include <QPushButton>
#include <QSvgRenderer>
#include <QTimer>
#include <QVBoxLayout>

#include "Chess/BoardWidget.h"
#include "Chess/InsertDiagramDialog.h"
#include "EmbedPython/ChessRoutines.h"

//: Dragging a piece produces a stream of positions. Rendering each of them
//: would be work thrown away before it is looked at.
static const int RENDER_DELAY_MS = 150;

//: The preview is shown at a fixed pixel size regardless of the millimetre
//: setting, because the point of the setting is how big the diagram is on the
//: page, and a preview that shrank as you reduced it would be answering a
//: question nobody asked.
static const int PREVIEW_PIXELS = 300;


InsertDiagramDialog::InsertDiagramDialog(const QString &fen, QWidget *parent)
    : QDialog(parent),
      m_board(nullptr),
      m_fenField(nullptr),
      m_preview(nullptr),
      m_status(nullptr),
      m_size(nullptr),
      m_orientation(nullptr),
      m_border(nullptr),
      m_coordinates(nullptr),
      m_marker(nullptr),
      m_caption(nullptr),
      m_renderTimer(new QTimer(this)),
      m_syncing(false)
{
    setWindowTitle(tr("Insert Diagram"));
    BuildUi();
    ConnectSignals();

    m_renderTimer->setSingleShot(true);
    m_renderTimer->setInterval(RENDER_DELAY_MS);

    if (!fen.isEmpty()) {
        m_board->setFen(fen);
    }
    m_fenField->setText(m_board->fen());
    m_fenField->setCursorPosition(0);
    Render();
}


void InsertDiagramDialog::BuildUi()
{
    // -- The position ------------------------------------------------------
    m_board = new BoardWidget(this);
    // Set-up rather than play mode: a diagram is a position, and most of the
    // ones worth printing are not reachable by playing moves from here.
    m_board->setMode(BoardWidget::Mode::Setup);
    m_board->setMinimumSize(PREVIEW_PIXELS, PREVIEW_PIXELS);

    m_fenField = new QLineEdit(this);
    m_fenField->setToolTip(tr("Type or paste a position, then press Enter"));

    QPushButton *paste = new QPushButton(tr("Paste"), this);
    QPushButton *start = new QPushButton(tr("Start position"), this);
    QPushButton *clear = new QPushButton(tr("Clear"), this);

    QHBoxLayout *fenRow = new QHBoxLayout();
    fenRow->addWidget(new QLabel(tr("FEN:"), this));
    fenRow->addWidget(m_fenField, 1);
    fenRow->addWidget(paste);

    QHBoxLayout *presetRow = new QHBoxLayout();
    presetRow->addWidget(start);
    presetRow->addWidget(clear);
    presetRow->addStretch();

    QVBoxLayout *left = new QVBoxLayout();
    left->addWidget(new QLabel(tr("Position"), this));
    left->addWidget(m_board, 1);
    left->addLayout(fenRow);
    left->addLayout(presetRow);

    // -- The diagram -------------------------------------------------------
    m_preview = new QLabel(this);
    m_preview->setMinimumSize(PREVIEW_PIXELS, PREVIEW_PIXELS);
    m_preview->setAlignment(Qt::AlignCenter);
    m_preview->setFrameShape(QFrame::StyledPanel);

    m_status = new QLabel(this);
    m_status->setWordWrap(true);
    m_status->setTextFormat(Qt::PlainText);

    m_size = new QDoubleSpinBox(this);
    m_size->setRange(20.0, 160.0);
    m_size->setSingleStep(2.5);
    m_size->setDecimals(1);
    m_size->setSuffix(tr(" mm"));
    m_size->setValue(45.0);
    m_size->setToolTip(tr("How wide the diagram is on the page"));

    m_orientation = new QComboBox(this);
    m_orientation->addItem(tr("White at the bottom"), QStringLiteral("white"));
    m_orientation->addItem(tr("Black at the bottom"), QStringLiteral("black"));

    m_border = new QComboBox(this);
    m_border->addItem(tr("Thin"),   QStringLiteral("thin"));
    m_border->addItem(tr("Double"), QStringLiteral("double"));
    m_border->addItem(tr("None"),   QStringLiteral("none"));

    m_coordinates = new QCheckBox(tr("Show coordinates"), this);
    m_marker = new QCheckBox(tr("Side-to-move marker"), this);
    m_marker->setChecked(true);
    m_marker->setToolTip(
        tr("The small square beside the board saying whose turn it is"));

    m_caption = new QLineEdit(this);
    m_caption->setPlaceholderText(tr("optional"));

    QFormLayout *form = new QFormLayout();
    form->addRow(tr("Size:"), m_size);
    form->addRow(tr("Orientation:"), m_orientation);
    form->addRow(tr("Border:"), m_border);
    form->addRow(QString(), m_coordinates);
    form->addRow(QString(), m_marker);
    form->addRow(tr("Caption:"), m_caption);

    QGroupBox *optionsBox = new QGroupBox(tr("Options"), this);
    optionsBox->setLayout(form);

    QVBoxLayout *right = new QVBoxLayout();
    right->addWidget(new QLabel(tr("Diagram"), this));
    right->addWidget(m_preview, 1);
    right->addWidget(m_status);
    right->addWidget(optionsBox);

    QHBoxLayout *columns = new QHBoxLayout();
    columns->addLayout(left, 1);
    columns->addLayout(right, 1);

    QDialogButtonBox *buttons = new QDialogButtonBox(
        QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    buttons->button(QDialogButtonBox::Ok)->setText(tr("Insert"));
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);

    QVBoxLayout *layout = new QVBoxLayout(this);
    layout->addLayout(columns, 1);
    layout->addWidget(buttons);

    connect(paste, &QPushButton::clicked, this, &InsertDiagramDialog::PasteFen);
    connect(start, &QPushButton::clicked, this, &InsertDiagramDialog::ResetPosition);
    connect(clear, &QPushButton::clicked, this, &InsertDiagramDialog::ClearPosition);
}


void InsertDiagramDialog::ConnectSignals()
{
    connect(m_renderTimer, &QTimer::timeout, this, &InsertDiagramDialog::Render);

    connect(m_board, &BoardWidget::positionChanged,
            this, &InsertDiagramDialog::OnBoardChanged);
    connect(m_fenField, &QLineEdit::returnPressed,
            this, &InsertDiagramDialog::OnFenEdited);
    connect(m_fenField, &QLineEdit::editingFinished,
            this, &InsertDiagramDialog::OnFenEdited);

    connect(m_size, QOverload<double>::of(&QDoubleSpinBox::valueChanged),
            this, &InsertDiagramDialog::ScheduleRender);
    connect(m_orientation, QOverload<int>::of(&QComboBox::currentIndexChanged),
            this, &InsertDiagramDialog::ScheduleRender);
    connect(m_border, QOverload<int>::of(&QComboBox::currentIndexChanged),
            this, &InsertDiagramDialog::ScheduleRender);
    connect(m_coordinates, &QCheckBox::toggled,
            this, &InsertDiagramDialog::ScheduleRender);
    connect(m_marker, &QCheckBox::toggled,
            this, &InsertDiagramDialog::ScheduleRender);
    connect(m_caption, &QLineEdit::textChanged,
            this, &InsertDiagramDialog::ScheduleRender);
}


// --------------------------------------------------------------------------
// State
// --------------------------------------------------------------------------

QString InsertDiagramDialog::fen() const
{
    return m_board->fen();
}


QJsonObject InsertDiagramDialog::options() const
{
    QJsonObject options;
    options["size_mm"] = m_size->value();
    options["orientation"] = m_orientation->currentData().toString();
    options["border"] = m_border->currentData().toString();
    options["coordinates"] = m_coordinates->isChecked();
    options["side_to_move"] = m_marker->isChecked() ? QStringLiteral("marker")
                                                    : QStringLiteral("none");
    const QString caption = m_caption->text().trimmed();
    if (!caption.isEmpty()) {
        options["caption"] = caption;
    }
    return options;
}


// --------------------------------------------------------------------------
// Rendering
// --------------------------------------------------------------------------

void InsertDiagramDialog::ScheduleRender()
{
    m_renderTimer->start();
}


void InsertDiagramDialog::accept()
{
    // A change made in the last moment is still waiting for its render, and
    // the drawing has to be of the position that goes with it.
    if (m_renderTimer->isActive()) {
        m_renderTimer->stop();
        Render();
    }
    QDialog::accept();
}


void InsertDiagramDialog::keyPressEvent(QKeyEvent *event)
{
    // Enter in the FEN field loads the position, as its tooltip says; it must
    // not reach the default button and insert it as well.
    const bool enter = event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter;
    if (enter && m_fenField->hasFocus()) {
        event->accept();
        return;
    }
    QDialog::keyPressEvent(event);
}


void InsertDiagramDialog::Render()
{
    QJsonObject request;
    request["fen"] = m_board->fen();
    request["options"] = options();

    ChessRoutines routines;
    const QString reply = routines.RenderDiagramInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        ShowProblem(ChessRoutines::ReplyError(reply));
        return;
    }

    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    m_svg = result.value("svg").toString();
    m_cacheKey = result.value("cache_key").toString();
    m_altText = result.value("alt_text").toString();

    QSvgRenderer renderer(m_svg.toUtf8());
    if (!renderer.isValid()) {
        // The core produced something the renderer will not read. Better to
        // say so than to show an empty box and let it into a book.
        ShowProblem(tr("The diagram could not be drawn."));
        return;
    }

    QPixmap pixmap(PREVIEW_PIXELS, PREVIEW_PIXELS);
    pixmap.fill(Qt::transparent);
    QPainter painter(&pixmap);
    painter.setRenderHint(QPainter::Antialiasing, true);
    renderer.render(&painter);
    painter.end();
    m_preview->setPixmap(pixmap);

    const int bytes = result.value("byte_size").toInt();
    m_status->setText(tr("%1 × %2 mm — %3 KB")
                          .arg(result.value("width_mm").toDouble(), 0, 'f', 1)
                          .arg(result.value("height_mm").toDouble(), 0, 'f', 1)
                          .arg(bytes / 1024.0, 0, 'f', 1));
}


void InsertDiagramDialog::ShowProblem(const QString &message)
{
    m_svg.clear();
    m_cacheKey.clear();
    m_altText.clear();
    m_preview->setPixmap(QPixmap());
    m_preview->setText(tr("No diagram"));
    m_status->setText(message);
}


// --------------------------------------------------------------------------
// Keeping the board and the FEN field in step
// --------------------------------------------------------------------------

void InsertDiagramDialog::OnBoardChanged(const QString &fen)
{
    if (m_syncing) {
        return;
    }
    m_syncing = true;
    m_fenField->setText(fen);
    m_fenField->setCursorPosition(0);
    m_syncing = false;
    ScheduleRender();
}


void InsertDiagramDialog::OnFenEdited()
{
    if (m_syncing) {
        return;
    }
    const QString text = m_fenField->text().trimmed();
    if (text.isEmpty() || text == m_board->fen()) {
        return;
    }
    m_syncing = true;
    if (!m_board->setFen(text)) {
        // The board kept the position it had and said why; put the field back
        // rather than leaving the two disagreeing.
        m_fenField->setText(m_board->fen());
        m_fenField->setCursorPosition(0);
    }
    m_syncing = false;
    ScheduleRender();
}


void InsertDiagramDialog::PasteFen()
{
    const QString text = QApplication::clipboard()->text().trimmed();
    if (text.isEmpty()) {
        return;
    }
    m_fenField->setText(text);
    OnFenEdited();
}


void InsertDiagramDialog::ResetPosition()
{
    m_board->resetToStartPosition();
}


void InsertDiagramDialog::ClearPosition()
{
    m_board->clearBoard();
}
