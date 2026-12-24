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
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QPainter>
#include <QTimer>
#include <QToolButton>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtConcurrent>
#include <QtMath>

#include "Chess/EnginePanel.h"
#include "EmbedPython/ChessRoutines.h"

//: How long the position has to stop changing before the engine is asked.
//: Arrow-keying through a game fires one search at the end, not one per move.
static const int DEBOUNCE_MS = 250;

//: The centipawn score at which the bar is considered full. Beyond four pawns
//: the game is decided and further filling says nothing.
static const double BAR_FULL_CP = 400.0;


// --------------------------------------------------------------------------
// The bar
// --------------------------------------------------------------------------

EvalBar::EvalBar(QWidget *parent)
    : QWidget(parent)
{
    setToolTip(tr("How the engine rates the position"));
}


QSize EvalBar::sizeHint() const
{
    return QSize(120, 18);
}


void EvalBar::setValue(int whiteCentipawns, const QString &text)
{
    // Squashed rather than clipped: a slow approach to the end of the bar
    // reads as "increasingly winning", and a hard stop at four pawns reads as
    // a broken widget.
    const double squashed = std::tanh(whiteCentipawns / BAR_FULL_CP);
    m_share = qBound(0.02, 0.5 + squashed / 2.0, 0.98);
    m_text = text;
    m_known = true;
    update();
}


void EvalBar::clear()
{
    m_known = false;
    m_text.clear();
    m_share = 0.5;
    update();
}


void EvalBar::paintEvent(QPaintEvent *)
{
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing, false);

    // Palette colours rather than fixed ones, so the bar follows the light and
    // dark themes instead of being a white rectangle on a dark pane.
    const QColor light = palette().color(QPalette::Base);
    const QColor dark = palette().color(QPalette::Text);

    const QRect area = rect().adjusted(0, 0, -1, -1);
    painter.fillRect(area, m_known ? dark : palette().color(QPalette::Mid));

    if (m_known) {
        QRect whiteArea = area;
        whiteArea.setWidth(int(area.width() * m_share));
        painter.fillRect(whiteArea, light);
    }

    painter.setPen(palette().color(QPalette::Mid));
    painter.drawRect(area);

    if (!m_text.isEmpty()) {
        // Drawn over whichever half is longer, in that half's contrasting
        // colour, so the number is legible wherever the split happens to be.
        const bool onWhite = m_share >= 0.5;
        painter.setPen(onWhite ? dark : light);
        painter.drawText(area.adjusted(4, 0, -4, 0),
                         onWhite ? Qt::AlignLeft | Qt::AlignVCenter
                                 : Qt::AlignRight | Qt::AlignVCenter,
                         m_text);
    }
}


// --------------------------------------------------------------------------
// The panel
// --------------------------------------------------------------------------

EnginePanel::EnginePanel(QWidget *parent)
    : QWidget(parent),
      m_settings(EngineSettings::load())
{
    BuildUi();

    m_debounce = new QTimer(this);
    m_debounce->setSingleShot(true);
    m_debounce->setInterval(DEBOUNCE_MS);
    connect(m_debounce, &QTimer::timeout, this, &EnginePanel::Analyse);

    m_analysisWatcher = new QFutureWatcher<QString>(this);
    connect(m_analysisWatcher, &QFutureWatcher<QString>::finished,
            this, &EnginePanel::AnalysisFinished);
}


EnginePanel::~EnginePanel()
{
    // The engine is a child process of this application, not of this widget,
    // so nothing else would reap it. Leaving Stockfish running with eight
    // threads after the window closes is the kind of bug users report as
    // "your program made my machine hot".
    // The worker owns the call into the embedded interpreter. Wait only while
    // the panel is being destroyed, never while the user is editing or
    // navigating. This also guarantees that the shared Python engine is not
    // closed underneath a still-running UCI request.
    const bool hadAnalysis = m_searching ||
        (m_analysisWatcher && m_analysisWatcher->isRunning()) ||
        m_activeSerial != 0;
    if (m_analysisWatcher && m_analysisWatcher->isRunning()) {
        m_analysisWatcher->waitForFinished();
    }
    if (m_running || hadAnalysis) {
        ChessRoutines routines;
        routines.EngineCloseInPython();
    }
}


void EnginePanel::BuildUi()
{
    QVBoxLayout *layout = new QVBoxLayout(this);
    layout->setContentsMargins(0, 0, 0, 0);
    layout->setSpacing(3);

    QHBoxLayout *top = new QHBoxLayout();
    top->setSpacing(4);

    m_toggle = new QToolButton(this);
    m_toggle->setText(tr("Analyse"));
    m_toggle->setToolTip(tr("Run the engine on whatever position is shown"));
    m_toggle->setCheckable(true);
    m_toggle->setAutoRaise(true);
    connect(m_toggle, &QToolButton::toggled, this, &EnginePanel::setRunning);
    top->addWidget(m_toggle);

    m_bar = new EvalBar(this);
    top->addWidget(m_bar, 1);

    layout->addLayout(top);

    m_summary = new QLabel(this);
    m_summary->setTextFormat(Qt::PlainText);
    m_summary->setWordWrap(true);
    layout->addWidget(m_summary);

    m_lines = new QTreeWidget(this);
    m_lines->setColumnCount(2);
    m_lines->setHeaderLabels(QStringList() << tr("Score") << tr("Line"));
    m_lines->setRootIsDecorated(false);
    m_lines->setUniformRowHeights(true);
    m_lines->setSelectionMode(QAbstractItemView::SingleSelection);
    m_lines->header()->setStretchLastSection(true);
    m_lines->setMaximumHeight(110);
    m_lines->setToolTip(tr("Double-click a line to play its first move"));
    connect(m_lines, &QTreeWidget::itemDoubleClicked,
            this, &EnginePanel::PlayLine);
    layout->addWidget(m_lines);
}


void EnginePanel::PlayLine(QTreeWidgetItem *item, int)
{
    if (!item || m_fen.isEmpty()) {
        return;
    }
    const QString uci = item->data(0, Qt::UserRole).toString();
    if (uci.isEmpty()) {
        return;
    }

    // Through the same call the board uses for a dragged piece. The engine
    // proposing a move does not make it legal, and there is one place that
    // decides that.
    QJsonObject request;
    request["fen"] = m_fen;
    request["uci"] = uci;

    ChessRoutines routines;
    const QString reply = routines.ApplyMoveInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        return;
    }
    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    if (!result.value("legal").toBool(false)) {
        return;
    }
    emit positionRequested(result.value("fen").toString());
}


void EnginePanel::reloadSettings()
{
    m_settings = EngineSettings::load();
    if (m_running) {
        // The options changed under a running engine; ask again with the new
        // ones rather than leaving a stale evaluation on screen.
        m_debounce->start();
    }
}


void EnginePanel::setPosition(const QString &fen)
{
    if (fen == m_fen) {
        return;
    }
    m_fen = fen;
    if (!m_running) {
        return;
    }
    // Restart the clock: while the author is arrow-keying through a game the
    // position changes faster than any engine can answer, and the one that
    // matters is the one they stop on.
    m_debounce->start();
}


void EnginePanel::setRunning(bool running)
{
    if (running == m_running) {
        return;
    }
    m_running = running;
    if (m_toggle->isChecked() != running) {
        m_toggle->setChecked(running);
    }

    if (!running) {
        ++m_requestSerial;
        m_debounce->stop();
        m_bar->clear();
        m_lines->clear();
        m_summary->setText(QString());
        return;
    }
    m_debounce->start();
}


void EnginePanel::Analyse()
{
    if (!m_running || m_fen.isEmpty() || m_searching ||
        (m_analysisWatcher && m_analysisWatcher->isRunning())) {
        return;
    }

    QJsonObject request;
    request["fen"] = m_fen;
    request["options"] = m_settings.optionsJson();
    request["limit"] = EngineSettings::limitJson(m_settings.panelMovetimeMs);
    request["multipv"] = m_settings.multipv;

    m_searching = true;
    m_activeFen = m_fen;
    m_activeSerial = ++m_requestSerial;
    const QString requestJson = QString::fromUtf8(
        QJsonDocument(request).toJson(QJsonDocument::Compact));

    // Engine searches can last hundreds of milliseconds or minutes. The
    // embedded Python bridge is thread-safe and serialises interpreter access,
    // so run the blocking call outside Qt's GUI thread. A changed position or
    // an explicit toggle-off invalidates the serial and makes the eventual
    // reply harmless.
    m_analysisWatcher->setFuture(QtConcurrent::run([requestJson]() {
        ChessRoutines routines;
        return routines.EngineAnalyseInPython(requestJson);
    }));
}


void EnginePanel::AnalysisFinished()
{
    m_searching = false;
    const QString reply = m_analysisWatcher->result();

    // Cancellation is cooperative at the UI boundary: the UCI call already
    // in flight is allowed to release Python and the engine cleanly, but its
    // result is never painted after the user moved away from it.
    if (!m_running || m_activeSerial != m_requestSerial ||
        m_activeFen != m_fen) {
        if (!m_running) {
            ChessRoutines routines;
            routines.EngineCloseInPython();
        } else {
            // The debounce for the position on screen fired while this search
            // was still running, and found the engine busy.
            m_debounce->start();
        }
        return;
    }

    if (!ChessRoutines::ReplyIsOk(reply)) {
        ShowUnavailable(ChessRoutines::ReplyError(reply));
        return;
    }

    const QJsonObject analysis =
        ChessRoutines::ReplyObject(reply).value("analysis").toObject();
    if (!analysis.value("ok").toBool(false)) {
        ShowUnavailable(analysis.value("error").toString());
        return;
    }

    const QJsonObject score = analysis.value("score").toObject();
    const QString text = score.value("text").toString();
    const int centipawns = score.value("mate").isNull()
        ? score.value("cp").toInt()
        // A mate does not have a centipawn score; the bar is pinned to the end
        // it is mate for rather than left where the last real score was. The
        // sign is the value's: a mate already on the board counts zero moves.
        : (score.value("value").toInt() > 0 ? 100000 : -100000);
    m_bar->setValue(centipawns, text);

    const QString terminal = analysis.value("terminal").toString();
    if (!terminal.isEmpty()) {
        m_summary->setText(tr("The game is over here (%1).").arg(terminal));
        m_lines->clear();
        return;
    }

    m_lines->clear();
    for (const QJsonValue &value : analysis.value("lines").toArray()) {
        const QJsonObject line = value.toObject();
        QStringList moves;
        for (const QJsonValue &san : line.value("pv_san").toArray()) {
            moves << san.toString();
        }
        const QJsonArray uciMoves = line.value("pv_uci").toArray();
        QTreeWidgetItem *item = new QTreeWidgetItem(m_lines);
        item->setText(0, line.value("score").toObject().value("text").toString());
        item->setText(1, moves.join(QChar(' ')));
        if (!uciMoves.isEmpty()) {
            item->setData(0, Qt::UserRole, uciMoves.first().toString());
        }
    }

    m_summary->setText(tr("depth %1").arg(analysis.value("depth").toInt()));
}


void EnginePanel::ShowUnavailable(const QString &reason)
{
    m_bar->clear();
    m_lines->clear();
    m_summary->setText(reason.isEmpty() ? tr("No engine.") : reason);

    // Turn the switch off rather than repeat the failure on every position.
    // The message stays on screen, so the reason does not vanish with it.
    m_toggle->blockSignals(true);
    m_toggle->setChecked(false);
    m_toggle->blockSignals(false);
    m_running = false;
    m_debounce->stop();
    emit statusMessage(tr("Engine analysis stopped: %1").arg(m_summary->text()));
}
