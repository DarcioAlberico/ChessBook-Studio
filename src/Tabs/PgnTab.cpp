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

#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QSplitter>
#include <QTextDocument>
#include <QTimer>
#include <QVBoxLayout>
#include <QWidget>

#include "Chess/BoardWidget.h"
#include "EmbedPython/ChessRoutines.h"
#include "ResourceObjects/PgnResource.h"
#include "Tabs/PgnTab.h"

//: Long enough that typing a move does not ask the core about every prefix of
//: it, short enough that arrowing through a game feels like the board is
//: attached to the caret rather than trailing it.
static const int REPLAY_DELAY_MS = 120;

//: Below this the board is unreadable and the text is what the tab is for.
static const int BOARD_PANEL_WIDTH = 260;


PgnTab::PgnTab(PgnResource *resource, int line_to_scroll_to,
               int position_to_scroll_to, QWidget *parent)
    :
    TextTab(resource, CodeViewEditor::Highlight_PGN, line_to_scroll_to,
            position_to_scroll_to, parent),
    m_board(nullptr),
    m_caption(nullptr),
    m_replayTimer(new QTimer(this)),
    m_lastFen(QString()),
    m_lastOffset(-1),
    m_lastRevision(-1)
{
    BuildBoardPanel();

    m_replayTimer->setSingleShot(true);
    m_replayTimer->setInterval(REPLAY_DELAY_MS);
    connect(m_replayTimer, &QTimer::timeout, this, &PgnTab::Replay);

    connect(m_wCodeView, SIGNAL(cursorPositionChanged()), this, SLOT(ScheduleReplay()));
    connect(m_wCodeView, SIGNAL(OpenClipEditorRequest(ClipEditorModel::clipEntry *)),
            this, SIGNAL(OpenClipEditorRequest(ClipEditorModel::clipEntry *)));

    // The document is loaded asynchronously by TextTab, so an immediate replay
    // would read an empty buffer. Schedule one for after that lands.
    QTimer::singleShot(0, this, SLOT(ScheduleReplay()));
}


void PgnTab::BuildBoardPanel()
{
    // TextTab has already put the editor in the tab's layout. Take it back out
    // and put both halves in a splitter, so the author decides how much of the
    // tab is board -- a file being proof-read wants a big one, a file being
    // retyped wants almost none.
    m_Layout->removeWidget(m_wCodeView);

    QWidget *panel = new QWidget(this);
    QVBoxLayout *panelLayout = new QVBoxLayout(panel);
    panelLayout->setContentsMargins(4, 4, 4, 4);
    panelLayout->setSpacing(4);

    m_board = new BoardWidget(panel);
    // Read-only: this board reports what the text says, and a piece dragged on
    // it would have nowhere to be written back to. Editing happens in the text.
    m_board->setMode(BoardWidget::Mode::View);

    m_caption = new QLabel(panel);
    m_caption->setTextFormat(Qt::PlainText);
    m_caption->setWordWrap(true);
    m_caption->setAlignment(Qt::AlignHCenter);

    panelLayout->addWidget(m_board, 1);
    panelLayout->addWidget(m_caption);

    QSplitter *splitter = new QSplitter(Qt::Horizontal, this);
    splitter->addWidget(m_wCodeView);
    splitter->addWidget(panel);
    splitter->setStretchFactor(0, 3);
    splitter->setStretchFactor(1, 1);
    splitter->setSizes(QList<int>() << (BOARD_PANEL_WIDTH * 3) << BOARD_PANEL_WIDTH);
    // Collapsing the editor would leave a PGN tab with no PGN in it.
    splitter->setCollapsible(0, false);

    m_Layout->addWidget(splitter);
}


void PgnTab::ScheduleReplay()
{
    m_replayTimer->start();
}


void PgnTab::Replay()
{
    const int offset = m_wCodeView->textCursor().position();
    const int revision = m_wCodeView->document()->revision();
    if (offset == m_lastOffset && revision == m_lastRevision) {
        return;   // nothing moved and nothing changed
    }
    m_lastOffset = offset;
    m_lastRevision = revision;

    // Only the game the caret is in, and only up to the caret, is sent. A
    // book's PGN runs to several megabytes and this call happens while the
    // author is arrowing through the moves.
    int start = 0;
    int length = 0;
    const QString slice = currentGameText(&start, &length).left(offset - start);

    QJsonObject request;
    request["text"] = slice;
    request["offset"] = slice.length();

    ChessRoutines routines;
    const QString reply = routines.CaretPosition(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        // The core is unreachable -- a packaging problem, not something the
        // author did. Leave the last good position up rather than blanking the
        // board on every keystroke; Chess > Diagnostics says what is wrong.
        return;
    }

    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    const QString fen = result.value("fen").toString();
    if (fen.isEmpty()) {
        return;
    }
    if (fen != m_lastFen) {
        m_lastFen = fen;
        m_board->setFen(fen);
    }

    // The number and the move, as in "24. Nxe6" or "24... Rxe6".
    const QString label = result.value("label").toString();
    const bool variation = result.value("in_variation").toBool(false);
    const QString unread = result.value("unread_token").toString();

    QString caption = label.isEmpty() ? tr("Start of game") : label;
    if (variation) {
        caption += QLatin1Char(' ') + tr("(variation)");
    }
    // Naming the token replay stopped on is the difference between "the board
    // is stuck" and "the move you are typing is not finished yet".
    if (!unread.isEmpty()) {
        caption += QLatin1Char('\n') + tr("stopped at \"%1\"").arg(unread);
    }
    m_caption->setText(caption);
}


QString PgnTab::currentGameText(int *start, int *length) const
{
    const QString text = m_wCodeView->toPlainText();
    int begin = 0;
    int count = 0;
    ChessRoutines::GameAt(text, m_wCodeView->textCursor().position(), &begin, &count);
    if (start) {
        *start = begin;
    }
    if (length) {
        *length = count;
    }
    return text.mid(begin, count);
}


void PgnTab::replaceRange(int start, int length, const QString &text)
{
    QTextCursor cursor = m_wCodeView->textCursor();
    // One edit rather than a delete and an insert: a single Undo puts the game
    // back the way the author wrote it, which is the least an editor can offer
    // for a change a machine suggested.
    cursor.beginEditBlock();
    cursor.setPosition(start);
    cursor.setPosition(start + length, QTextCursor::KeepAnchor);
    cursor.insertText(text);
    cursor.endEditBlock();
    m_wCodeView->setTextCursor(cursor);
}
