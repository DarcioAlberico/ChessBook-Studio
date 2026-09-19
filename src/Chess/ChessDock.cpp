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

#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QSplitter>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWidget>

#include "Chess/BoardWidget.h"
#include "Chess/ChessDock.h"
#include "Chess/EnginePanel.h"
#include "Chess/MoveListWidget.h"

ChessDock::ChessDock(QWidget *parent)
    : QDockWidget(parent)
{
    setWindowTitle(tr("Chess"));
    setAllowedAreas(Qt::LeftDockWidgetArea | Qt::RightDockWidgetArea);
    setupUi();
    connectSignals();
    refreshReadout(m_board->fen());
}


void ChessDock::setupUi()
{
    QWidget *contents = new QWidget(this);
    QVBoxLayout *layout = new QVBoxLayout(contents);
    layout->setContentsMargins(4, 4, 4, 4);
    layout->setSpacing(4);

    m_board = new BoardWidget(contents);
    m_moveList = new MoveListWidget(contents);

    // Named for the accessibility tree. A dock of unlabelled custom widgets is
    // announced as a stack of panels, and a screen reader user has no way to
    // tell which one they have tabbed into.
    m_moveList->setAccessibleName(tr("Moves"));
    m_moveList->setAccessibleDescription(
        tr("The game's moves and variations. Arrow keys move through them."));

    // A splitter rather than a fixed ratio: an author reading long analysis
    // wants the list, one arranging a position wants the board, and the dock
    // cannot know which.
    QSplitter *splitter = new QSplitter(Qt::Vertical, contents);
    splitter->addWidget(m_board);
    splitter->addWidget(m_moveList);
    splitter->setStretchFactor(0, 3);
    splitter->setStretchFactor(1, 2);

    // -- Navigation --------------------------------------------------------
    QHBoxLayout *controls = new QHBoxLayout();
    controls->setSpacing(2);

    struct Button { const char *text; const char *tip; const char *slot; };
    const Button buttons[] = {
        {"|<", QT_TR_NOOP("Go to the start of the game"), SLOT(goToStart())},
        {"<",  QT_TR_NOOP("Previous move"),               SLOT(goToPrevious())},
        {">",  QT_TR_NOOP("Next move"),                   SLOT(goToNext())},
        {">|", QT_TR_NOOP("Go to the end of the game"),   SLOT(goToEnd())},
    };
    for (const Button &spec : buttons) {
        QToolButton *button = new QToolButton(contents);
        button->setText(QString::fromLatin1(spec.text));
        button->setToolTip(tr(spec.tip));
        button->setAutoRaise(true);
        connect(button, SIGNAL(clicked()), m_moveList, spec.slot);
        controls->addWidget(button);
    }

    controls->addSpacing(8);

    QToolButton *flip = new QToolButton(contents);
    flip->setText(QString::fromUtf8("⇅"));
    flip->setToolTip(tr("Flip the board"));
    flip->setAutoRaise(true);
    connect(flip, &QToolButton::clicked, this, &ChessDock::flipBoard);
    controls->addWidget(flip);

    m_setupButton = new QToolButton(contents);
    m_setupButton->setText(tr("Set up"));
    m_setupButton->setToolTip(tr("Place pieces by hand instead of playing moves"));
    m_setupButton->setCheckable(true);
    m_setupButton->setAutoRaise(true);
    connect(m_setupButton, &QToolButton::toggled,
            this, &ChessDock::toggleSetupMode);
    controls->addWidget(m_setupButton);

    controls->addStretch();

    m_caption = new QLabel(contents);
    m_caption->setTextFormat(Qt::PlainText);
    controls->addWidget(m_caption);

    // -- FEN ---------------------------------------------------------------
    QHBoxLayout *fenRow = new QHBoxLayout();
    fenRow->setSpacing(4);
    QLabel *fenLabel = new QLabel(tr("FEN:"), contents);
    m_fenField = new QLineEdit(contents);
    m_fenField->setToolTip(tr("Type or paste a position, then press Enter"));
    // setBuddy rather than only a label beside it: that is what makes a screen
    // reader read "FEN" when the focus lands in the box, and what makes Alt+F
    // reach it.
    fenLabel->setBuddy(m_fenField);
    m_fenField->setAccessibleName(tr("Position as FEN"));
    fenRow->addWidget(fenLabel);
    fenRow->addWidget(m_fenField, 1);

    QToolButton *copy = new QToolButton(contents);
    copy->setText(tr("Copy"));
    copy->setAutoRaise(true);
    connect(copy, &QToolButton::clicked, this, &ChessDock::copyFen);
    fenRow->addWidget(copy);

    QToolButton *paste = new QToolButton(contents);
    paste->setText(tr("Paste"));
    paste->setAutoRaise(true);
    connect(paste, &QToolButton::clicked, this, &ChessDock::pasteFen);
    fenRow->addWidget(paste);

    // -- Engine ------------------------------------------------------------
    // Below the FEN row rather than inside the splitter: it is a strip and a
    // short list, and giving it a draggable share of the pane would invite
    // dragging the board away to make room for three lines of analysis.
    m_engine = new EnginePanel(contents);
    m_engine->hide();   // shown only once an engine is known to exist

    layout->addWidget(splitter, 1);
    layout->addLayout(controls);
    layout->addLayout(fenRow);
    layout->addWidget(m_engine);
    setWidget(contents);
}


void ChessDock::setEngineAvailable(bool available)
{
    m_engine->setVisible(available);
    if (!available) {
        m_engine->setRunning(false);
    }
}


void ChessDock::connectSignals()
{
    connect(m_board, &BoardWidget::positionChanged,
            this, &ChessDock::onBoardPositionChanged);
    connect(m_board, &BoardWidget::movePlayed,
            this, &ChessDock::onMovePlayed);
    connect(m_board, &BoardWidget::statusMessage,
            this, &ChessDock::statusMessage);
    // The keyboard cursor's square, said out loud. The status bar is where a
    // screen reader looks for what just changed, and it is also the only way a
    // sighted keyboard user reads a square they are not looking at.
    connect(m_board, &BoardWidget::squareAnnounced,
            this, &ChessDock::statusMessage);

    connect(m_moveList, &MoveListWidget::positionSelected,
            this, &ChessDock::onMoveSelected);
    connect(m_moveList, &MoveListWidget::gameEdited,
            this, &ChessDock::gameEdited);
    connect(m_moveList, &MoveListWidget::statusMessage,
            this, &ChessDock::statusMessage);

    connect(m_fenField, &QLineEdit::returnPressed,
            this, &ChessDock::onFenEdited);

    // The engine is fed from refreshReadout rather than from the board's
    // positionChanged signal. That signal fires on a *change*, and the board
    // starts life showing the opening position without ever having changed to
    // it -- so switching the engine on before touching anything analysed
    // nothing at all, silently. refreshReadout is the one place that knows
    // what the board is showing, whoever put it there.
    connect(m_engine, &EnginePanel::positionRequested,
            this, &ChessDock::setFen);
    connect(m_engine, &EnginePanel::statusMessage,
            this, &ChessDock::statusMessage);
}


// --------------------------------------------------------------------------
// State
// --------------------------------------------------------------------------

QString ChessDock::fen() const
{
    return m_board->fen();
}


QJsonObject ChessDock::game() const
{
    return m_moveList->game();
}


void ChessDock::setGame(const QJsonObject &game)
{
    m_syncing = true;
    m_moveList->setGame(game);
    m_syncing = false;
    // Let the list drive the board to its own first move, so the two agree
    // from the outset rather than showing different positions.
    m_board->setFen(m_moveList->selectedFen());
    refreshReadout(m_board->fen());
}


void ChessDock::setFen(const QString &fen)
{
    m_syncing = true;
    m_board->setFen(fen);
    m_syncing = false;
    refreshReadout(m_board->fen());
}


void ChessDock::syncToFen(const QString &fen)
{
    if (fen.isEmpty() || fen == m_board->fen()) {
        return;
    }
    m_syncing = true;
    m_board->setFen(fen);
    m_moveList->selectFen(fen);
    m_syncing = false;
    refreshReadout(m_board->fen());
}


void ChessDock::refreshReadout(const QString &fen)
{
    if (m_fenField->text() != fen) {
        m_fenField->setText(fen);
        m_fenField->setCursorPosition(0);
    }
    const QStringList parts = fen.split(QLatin1Char(' '));
    const bool black = parts.size() > 1 && parts.at(1) == QLatin1String("b");
    m_caption->setText(black ? tr("Black to move") : tr("White to move"));
    m_engine->setPosition(fen);
}


// --------------------------------------------------------------------------
// Wiring
// --------------------------------------------------------------------------

void ChessDock::onBoardPositionChanged(const QString &fen)
{
    refreshReadout(fen);
    if (m_syncing) {
        return;
    }
    emit positionActivated(fen);
}


void ChessDock::onMoveSelected(const QString &fen)
{
    if (fen.isEmpty()) {
        return;
    }
    const bool wasSyncing = m_syncing;
    m_syncing = true;
    m_board->setFen(fen);
    m_syncing = wasSyncing;

    refreshReadout(fen);
    if (!wasSyncing) {
        emit positionActivated(fen);
    }
}


void ChessDock::onMovePlayed(const QString &san, const QString &uci,
                             const QString &fen)
{
    refreshReadout(fen);
    emit movePlayed(san, uci, fen);
}


void ChessDock::onFenEdited()
{
    const QString text = m_fenField->text().trimmed();
    if (text.isEmpty() || text == m_board->fen()) {
        return;
    }
    if (!m_board->setFen(text)) {
        // setFen reported why and kept the old position; put the field back
        // so the box and the board do not disagree.
        refreshReadout(m_board->fen());
        return;
    }
    m_moveList->selectFen(m_board->fen());
    emit positionActivated(m_board->fen());
}


// --------------------------------------------------------------------------
// Actions
// --------------------------------------------------------------------------

void ChessDock::flipBoard()
{
    m_board->flip();
}


void ChessDock::toggleSetupMode(bool enabled)
{
    m_board->setMode(enabled ? BoardWidget::Mode::Setup
                             : BoardWidget::Mode::Play);
    emit statusMessage(enabled
        ? tr("Set-up mode: drag pieces to place them, right-click a square to choose one.")
        : tr("Play mode."));
}


void ChessDock::copyFen()
{
    m_board->copyFen();
}


void ChessDock::pasteFen()
{
    if (m_board->pasteFen()) {
        m_moveList->selectFen(m_board->fen());
        emit positionActivated(m_board->fen());
    }
}
