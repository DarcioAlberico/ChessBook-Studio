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
#ifndef GAMEANALYSISDIALOG_H
#define GAMEANALYSISDIALOG_H

#include <QDialog>
#include <QFutureWatcher>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include "Chess/EngineSettings.h"

class QLabel;
class QProgressBar;
class QPushButton;
class QTabWidget;
class QTreeWidget;
class QTreeWidgetItem;

/**
 * Run the engine over a whole game and offer what it found.
 *
 * chessbook/ROADMAP.md Phase 6, items 4 to 7: the background pass, the NAG
 * suggestions, the assisted validation and the diagram candidates. They are
 * one dialog because they are one pass -- searching the position twice to
 * answer two questions about it would double a run that is already the slowest
 * thing here.
 *
 * **Nothing is applied.** The dialog returns lists of what the reviewer
 * ticked; writing them into the game is the caller's business. The roadmap is
 * explicit that an engine's opinion arrives as a suggestion, and a dialog that
 * edited the author's analysis on OK would be a different product.
 *
 * Each UCI request runs on Qt's worker pool. Between positions the window
 * repaints and Cancel is handled, while the embedded Python bridge serialises
 * access to the interpreter.
 */
class GameAnalysisDialog : public QDialog
{
    Q_OBJECT

public:
    /** One accepted NAG suggestion. */
    struct NagChange {
        QList<int> path;   ///< Where in the game tree, as core/edit.py addresses it
        QList<int> nags;   ///< The complete replacement set for that move
        QString san;
    };

    GameAnalysisDialog(const QJsonObject &game, QWidget *parent = nullptr);
    ~GameAnalysisDialog() override;

    /** The suggestions the reviewer ticked, in game order. */
    QList<NagChange> acceptedNags() const;

    /** The positions ticked for a diagram, in game order. */
    QStringList acceptedDiagrams() const;

private slots:
    /** Start, or cancel a run in progress. */
    void ToggleRun();

    /** Analyse the next position and queue the one after it. */
    void RunStep();

    /** Consume one worker result without touching the UI from the worker. */
    void StepFinished();

    /** Put the position of a double-clicked row on the board. */
    void ShowRow(QTreeWidgetItem *item, int column);

private:
    void BuildUi();

    /** Ask the core which positions this game needs. */
    bool LoadPlan();

    /** Hand the collected evaluations back for judging, and fill the tabs. */
    void Review();

    void FillAssessments(const QJsonObject &review);
    void FillFindings(const QJsonObject &review);
    void FillDiagrams(const QJsonObject &review);
    void FillSummary(const QJsonObject &review);

    void SetRunning(bool running);

signals:
    /** The reviewer asked to look at a position. */
    void positionRequested(const QString &fen);

private:
    QJsonObject m_game;
    EngineSettings m_settings;

    /** The plan the core returned: moves to judge, positions to search. */
    QJsonObject m_plan;
    QStringList m_positions;

    /** FEN to the analysis reply for it. Handed back whole for the review. */
    QJsonObject m_evaluations;

    QTabWidget *m_tabs = nullptr;
    QTreeWidget *m_assessments = nullptr;
    QTreeWidget *m_findings = nullptr;
    QTreeWidget *m_diagrams = nullptr;
    QLabel *m_summary = nullptr;
    QProgressBar *m_progress = nullptr;
    QPushButton *m_runButton = nullptr;
    QFutureWatcher<QString> *m_stepWatcher = nullptr;

    int m_next = 0;
    bool m_running = false;
    QString m_engineName;
    QString m_activeFen;
    quint64 m_runSerial = 0;
    quint64 m_activeRunSerial = 0;
};

#endif // GAMEANALYSISDIALOG_H
