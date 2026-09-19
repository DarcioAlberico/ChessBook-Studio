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
#include <QDialogButtonBox>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLabel>
#include <QProgressBar>
#include <QPushButton>
#include <QTabWidget>
#include <QTimer>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtConcurrent>

#include "Chess/GameAnalysisDialog.h"
#include "EmbedPython/ChessRoutines.h"

//: Where a row keeps what the caller will need if it is ticked.
static const int ROLE_PATH = Qt::UserRole;
static const int ROLE_NAGS = Qt::UserRole + 1;
static const int ROLE_FEN = Qt::UserRole + 2;


GameAnalysisDialog::GameAnalysisDialog(const QJsonObject &game, QWidget *parent)
    : QDialog(parent),
      m_game(game),
      m_settings(EngineSettings::load())
{
    setWindowTitle(tr("Analyse Game"));
    resize(760, 520);
    BuildUi();

    m_stepWatcher = new QFutureWatcher<QString>(this);
    connect(m_stepWatcher, &QFutureWatcher<QString>::finished,
            this, &GameAnalysisDialog::StepFinished);

    if (!LoadPlan()) {
        return;
    }
    m_progress->setMaximum(m_positions.size());
    m_summary->setText(tr("%n position(s) to look at. Press Analyse to start.",
                          "", m_positions.size()));
}


GameAnalysisDialog::~GameAnalysisDialog()
{
    // A run left half-finished leaves an engine running with the hash the user
    // configured. Nothing else would shut it down.
    if (m_stepWatcher && m_stepWatcher->isRunning()) {
        m_stepWatcher->waitForFinished();
    }
    ChessRoutines routines;
    routines.EngineCloseInPython();
}


void GameAnalysisDialog::BuildUi()
{
    QVBoxLayout *layout = new QVBoxLayout(this);

    QLabel *intro = new QLabel(
        tr("The engine's opinion, offered rather than applied. Tick what you "
           "want to keep; nothing is written into the game until you press OK, "
           "and nothing at all is written into the book."), this);
    intro->setWordWrap(true);
    layout->addWidget(intro);

    m_tabs = new QTabWidget(this);

    m_assessments = new QTreeWidget(m_tabs);
    m_assessments->setColumnCount(6);
    m_assessments->setHeaderLabels(QStringList()
        << tr("Move") << tr("Judgement") << tr("Lost")
        << tr("Engine's move") << tr("Score") << tr("Suggested"));
    m_assessments->setRootIsDecorated(false);
    m_assessments->setUniformRowHeights(true);
    m_assessments->setAlternatingRowColors(true);
    connect(m_assessments, &QTreeWidget::itemDoubleClicked,
            this, &GameAnalysisDialog::ShowRow);
    m_tabs->addTab(m_assessments, tr("Moves"));

    m_findings = new QTreeWidget(m_tabs);
    m_findings->setColumnCount(3);
    m_findings->setHeaderLabels(QStringList()
        << tr("Severity") << tr("Move") << tr("What"));
    m_findings->setRootIsDecorated(false);
    m_findings->header()->setStretchLastSection(true);
    connect(m_findings, &QTreeWidget::itemDoubleClicked,
            this, &GameAnalysisDialog::ShowRow);
    m_tabs->addTab(m_findings, tr("Findings"));

    m_diagrams = new QTreeWidget(m_tabs);
    m_diagrams->setColumnCount(3);
    m_diagrams->setHeaderLabels(QStringList()
        << tr("Move") << tr("Swing") << tr("Why"));
    m_diagrams->setRootIsDecorated(false);
    m_diagrams->header()->setStretchLastSection(true);
    connect(m_diagrams, &QTreeWidget::itemDoubleClicked,
            this, &GameAnalysisDialog::ShowRow);
    m_tabs->addTab(m_diagrams, tr("Diagrams"));

    layout->addWidget(m_tabs, 1);

    m_summary = new QLabel(this);
    m_summary->setWordWrap(true);
    layout->addWidget(m_summary);

    QHBoxLayout *bottom = new QHBoxLayout();
    m_progress = new QProgressBar(this);
    m_progress->setValue(0);
    bottom->addWidget(m_progress, 1);

    m_runButton = new QPushButton(tr("Analyse"), this);
    connect(m_runButton, &QPushButton::clicked, this, &GameAnalysisDialog::ToggleRun);
    bottom->addWidget(m_runButton);
    layout->addLayout(bottom);

    QDialogButtonBox *buttons =
        new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    buttons->button(QDialogButtonBox::Ok)->setText(tr("Apply Ticked"));
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    layout->addWidget(buttons);
}


bool GameAnalysisDialog::LoadPlan()
{
    QJsonObject request;
    request["game"] = m_game;
    request["include_variations"] = m_settings.includeVariations;

    ChessRoutines routines;
    const QString reply = routines.EnginePlanInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        m_summary->setText(ChessRoutines::ReplyError(reply));
        m_runButton->setEnabled(false);
        return false;
    }

    m_plan = ChessRoutines::ReplyObject(reply).value("plan").toObject();
    m_positions.clear();
    for (const QJsonValue &value : m_plan.value("positions").toArray()) {
        m_positions << value.toString();
    }

    if (m_positions.isEmpty()) {
        // A game with no positions on its moves, which is what an outline that
        // was typed rather than played looks like. Saying so beats a progress
        // bar that finishes instantly and reports nothing.
        m_summary->setText(
            tr("This game carries no positions to analyse. Games imported from "
               "PGN carry them; one assembled by hand may not."));
        m_runButton->setEnabled(false);
        return false;
    }
    return true;
}


// --------------------------------------------------------------------------
// The run
// --------------------------------------------------------------------------

void GameAnalysisDialog::SetRunning(bool running)
{
    m_running = running;
    if (!running) {
        ++m_runSerial;
    }
    m_runButton->setText(running ? tr("Stop") : tr("Analyse"));
}


void GameAnalysisDialog::ToggleRun()
{
    if (m_running) {
        SetRunning(false);
        m_summary->setText(tr("Stopped after %n position(s).", "", m_next));
        // Do not enter Python for the review while the worker still owns the
        // interpreter. StepFinished will review the partial run after the
        // in-flight UCI request has released it.
        if (!m_stepWatcher || !m_stepWatcher->isRunning()) {
            Review();
        }
        return;
    }

    m_next = 0;
    m_evaluations = QJsonObject();
    m_progress->setValue(0);
    SetRunning(true);
    QTimer::singleShot(0, this, &GameAnalysisDialog::RunStep);
}


void GameAnalysisDialog::RunStep()
{
    if (!m_running || m_next >= m_positions.size() ||
        (m_stepWatcher && m_stepWatcher->isRunning())) {
        if (m_running) {
            SetRunning(false);
            m_summary->setText(tr("Done."));
            Review();
        }
        return;
    }

    const QString fen = m_positions.at(m_next);
    m_activeFen = fen;

    QJsonObject request;
    request["fen"] = fen;
    request["options"] = m_settings.optionsJson();
    request["limit"] = EngineSettings::limitJson(m_settings.gameMovetimeMs);
    request["multipv"] = qMax(2, m_settings.multipv);   // a second line proves "only move"

    const QString requestJson = QString::fromUtf8(
        QJsonDocument(request).toJson(QJsonDocument::Compact));
    m_activeRunSerial = ++m_runSerial;
    m_stepWatcher->setFuture(QtConcurrent::run([requestJson]() {
        ChessRoutines routines;
        return routines.EngineStepInPython(requestJson);
    }));
}


void GameAnalysisDialog::StepFinished()
{
    const QString reply = m_stepWatcher->result();
    if (!m_running || m_activeRunSerial != m_runSerial) {
        if (!m_running && !m_evaluations.isEmpty()) {
            Review();
        }
        return;
    }

    if (!ChessRoutines::ReplyIsOk(reply)) {
        SetRunning(false);
        m_summary->setText(ChessRoutines::ReplyError(reply));
        Review();
        return;
    }

    const QJsonObject analysis =
        ChessRoutines::ReplyObject(reply).value("analysis").toObject();
    if (!analysis.value("ok").toBool(false)) {
        // One failure is the engine, not the position: stop rather than spend
        // a minute collecting the same message eighty times.
        SetRunning(false);
        m_summary->setText(tr("The engine stopped: %1")
                               .arg(analysis.value("error").toString()));
        Review();
        return;
    }

    if (m_engineName.isEmpty()) {
        m_engineName = ChessRoutines::ReplyObject(reply)
                           .value("engine").toObject().value("name").toString();
    }

    m_evaluations[m_activeFen] = analysis;
    ++m_next;
    m_progress->setValue(m_next);
    m_summary->setText(tr("%1 of %2...").arg(m_next).arg(m_positions.size()));

    // Queued rather than looped: between positions the window repaints and
    // Stop is handled. The actual UCI call is on Qt's worker pool.
    QTimer::singleShot(0, this, &GameAnalysisDialog::RunStep);
}


void GameAnalysisDialog::Review()
{
    if (m_evaluations.isEmpty()) {
        return;
    }

    QJsonObject request;
    request["game"] = m_game;
    request["plan"] = m_plan;
    request["evaluations"] = m_evaluations;

    QApplication::setOverrideCursor(Qt::WaitCursor);
    ChessRoutines routines;
    const QString reply = routines.EngineReviewInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    QApplication::restoreOverrideCursor();

    if (!ChessRoutines::ReplyIsOk(reply)) {
        m_summary->setText(ChessRoutines::ReplyError(reply));
        return;
    }

    const QJsonObject review =
        ChessRoutines::ReplyObject(reply).value("review").toObject();
    FillAssessments(review);
    FillFindings(review);
    FillDiagrams(review);
    FillSummary(review);
}


// --------------------------------------------------------------------------
// Filling the tabs
// --------------------------------------------------------------------------

static QString JudgementText(const QString &category)
{
    if (category == QLatin1String("blunder")) {
        return GameAnalysisDialog::tr("blunder");
    }
    if (category == QLatin1String("mistake")) {
        return GameAnalysisDialog::tr("mistake");
    }
    if (category == QLatin1String("inaccuracy")) {
        return GameAnalysisDialog::tr("inaccuracy");
    }
    if (category == QLatin1String("best")) {
        return GameAnalysisDialog::tr("best");
    }
    return QString();
}


static QString MoveLabel(const QJsonObject &entry)
{
    const int ply = entry.value("ply").toInt();
    const int number = (ply + 1) / 2;
    const bool white = (ply % 2) == 1;
    return QString("%1%2 %3")
        .arg(number)
        .arg(white ? QString(".") : QString("..."),
             entry.value("san").toString());
}


void GameAnalysisDialog::FillAssessments(const QJsonObject &review)
{
    m_assessments->clear();

    for (const QJsonValue &value : review.value("assessments").toArray()) {
        const QJsonObject entry = value.toObject();
        const QJsonArray suggested = entry.value("suggested_nags").toArray();
        const QString judgement = JudgementText(entry.value("category").toString());

        // A row has to earn its place: something to act on, something wrong,
        // or a mate that was there and was not taken. "Best" is none of those
        // -- it is the engine agreeing with the author, which is the ordinary
        // case in a game worth publishing. Counting it as news put sixty-two
        // rows in front of a reviewer looking for two, which is a list nobody
        // reads to the end, and the end is where the blunders are.
        const QString category = entry.value("category").toString();
        const bool worthReading =
            category == QLatin1String("blunder") ||
            category == QLatin1String("mistake") ||
            category == QLatin1String("inaccuracy");
        if (suggested.isEmpty() && !worthReading
            && !entry.value("missed_mate").toBool(false)) {
            continue;
        }

        QTreeWidgetItem *item = new QTreeWidgetItem(m_assessments);
        item->setText(0, MoveLabel(entry));
        item->setText(1, entry.value("missed_mate").toBool(false)
                             ? tr("%1 (mate missed)").arg(judgement).trimmed()
                             : judgement);
        item->setText(2, entry.value("loss").toDouble() >= 0.05
                             ? tr("%1%").arg(entry.value("loss").toDouble(), 0, 'f', 1)
                             : QString());
        item->setText(3, entry.value("best_san").toString());
        item->setText(4, entry.value("score_after").toObject().value("text").toString());

        QStringList symbols;
        for (const QJsonValue &nag : suggested) {
            symbols << QString("$%1").arg(nag.toInt());
        }
        item->setText(5, symbols.join(QChar(' ')));

        // Only rows that would change something are tickable, and none start
        // ticked: this is a review, and a dialog that pre-agreed with itself
        // would be applying the engine's opinion by default.
        if (!suggested.isEmpty()) {
            item->setCheckState(0, Qt::Unchecked);
            item->setData(0, ROLE_PATH, entry.value("path").toArray().toVariantList());
            item->setData(0, ROLE_NAGS, suggested.toVariantList());
        }
        // The position *before* the move: the one the player had to solve, and
        // the one a reader wants on the board when they ask what went wrong.
        item->setData(0, ROLE_FEN, entry.value("fen_before").toString());
    }

    m_assessments->resizeColumnToContents(0);
    m_assessments->resizeColumnToContents(1);
    m_tabs->setTabText(0, tr("Moves (%1)").arg(m_assessments->topLevelItemCount()));
}


void GameAnalysisDialog::FillFindings(const QJsonObject &review)
{
    m_findings->clear();
    for (const QJsonValue &value : review.value("findings").toArray()) {
        const QJsonObject entry = value.toObject();
        QTreeWidgetItem *item = new QTreeWidgetItem(m_findings);
        item->setText(0, entry.value("severity").toString());
        item->setText(1, QString::number((entry.value("ply").toInt() + 1) / 2));
        item->setText(2, entry.value("message").toString());
        item->setData(0, ROLE_FEN, entry.value("fen").toString());
    }
    m_findings->resizeColumnToContents(0);
    m_tabs->setTabText(1, tr("Findings (%1)").arg(m_findings->topLevelItemCount()));
}


void GameAnalysisDialog::FillDiagrams(const QJsonObject &review)
{
    m_diagrams->clear();
    for (const QJsonValue &value : review.value("diagrams").toArray()) {
        const QJsonObject entry = value.toObject();
        QTreeWidgetItem *item = new QTreeWidgetItem(m_diagrams);
        item->setCheckState(0, Qt::Unchecked);
        item->setText(0, QString::number((entry.value("ply").toInt() + 1) / 2));
        item->setText(1, tr("%1%").arg(entry.value("swing").toDouble(), 0, 'f', 1));
        item->setText(2, entry.value("reason").toString());
        item->setData(0, ROLE_FEN, entry.value("fen").toString());
    }
    m_diagrams->resizeColumnToContents(0);
    m_tabs->setTabText(2, tr("Diagrams (%1)").arg(m_diagrams->topLevelItemCount()));
}


void GameAnalysisDialog::FillSummary(const QJsonObject &review)
{
    const QJsonObject summary = review.value("summary").toObject();
    const QJsonObject white = summary.value("white").toObject();
    const QJsonObject black = summary.value("black").toObject();

    const auto describe = [](const QJsonObject &side) {
        return tr("%1 blunders, %2 mistakes, %3 inaccuracies (average %4% lost)")
            .arg(side.value("blunder").toInt())
            .arg(side.value("mistake").toInt())
            .arg(side.value("inaccuracy").toInt())
            .arg(side.value("average_loss").toDouble(), 0, 'f', 1);
    };

    QStringList lines;
    if (!m_engineName.isEmpty()) {
        lines << m_engineName;
    }
    lines << tr("White: %1").arg(describe(white));
    lines << tr("Black: %1").arg(describe(black));
    if (m_next < m_positions.size()) {
        lines << tr("Analysed %1 of %2 positions; the rest were not looked at.")
                     .arg(m_next).arg(m_positions.size());
    }
    m_summary->setText(lines.join(QLatin1String("  --  ")));
}


// --------------------------------------------------------------------------
// What the caller gets
// --------------------------------------------------------------------------

QList<GameAnalysisDialog::NagChange> GameAnalysisDialog::acceptedNags() const
{
    QList<NagChange> accepted;
    for (int row = 0; row < m_assessments->topLevelItemCount(); ++row) {
        QTreeWidgetItem *item = m_assessments->topLevelItem(row);
        if (item->checkState(0) != Qt::Checked) {
            continue;
        }
        NagChange change;
        change.san = item->text(0);
        for (const QVariant &value : item->data(0, ROLE_PATH).toList()) {
            change.path << value.toInt();
        }
        for (const QVariant &value : item->data(0, ROLE_NAGS).toList()) {
            change.nags << value.toInt();
        }
        if (!change.path.isEmpty()) {
            accepted << change;
        }
    }
    return accepted;
}


QStringList GameAnalysisDialog::acceptedDiagrams() const
{
    QStringList accepted;
    for (int row = 0; row < m_diagrams->topLevelItemCount(); ++row) {
        QTreeWidgetItem *item = m_diagrams->topLevelItem(row);
        if (item->checkState(0) == Qt::Checked) {
            const QString fen = item->data(0, ROLE_FEN).toString();
            if (!fen.isEmpty()) {
                accepted << fen;
            }
        }
    }
    return accepted;
}


void GameAnalysisDialog::ShowRow(QTreeWidgetItem *item, int)
{
    if (!item) {
        return;
    }
    const QString fen = item->data(0, ROLE_FEN).toString();
    if (!fen.isEmpty()) {
        emit positionRequested(fen);
    }
}
