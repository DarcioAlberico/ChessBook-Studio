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
#ifndef ENGINEPANEL_H
#define ENGINEPANEL_H

#include <QString>
#include <QWidget>
#include <QFutureWatcher>

#include "Chess/EngineSettings.h"

class QLabel;
class QTimer;
class QToolButton;
class QTreeWidget;
class QTreeWidgetItem;

/**
 * The evaluation bar: how the position stands, and what the engine would play.
 *
 * A strip that fills from one end for White and from the other for Black. It
 * is the standard way this is drawn and it is worth copying, because the thing
 * an author wants from it is a glance -- not a number they have to read.
 */
class EvalBar : public QWidget
{
    Q_OBJECT

public:
    explicit EvalBar(QWidget *parent = nullptr);

    /** Set from a centipawn score, White's point of view. */
    void setValue(int whiteCentipawns, const QString &text);

    /** No evaluation yet, or the engine went away. */
    void clear();

    QSize sizeHint() const override;

protected:
    void paintEvent(QPaintEvent *event) override;

private:
    /** 0..1, the share of the bar that belongs to White. */
    double m_share = 0.5;
    QString m_text;
    bool m_known = false;
};


/**
 * The engine half of the chess pane.
 *
 * chessbook/SPEC.md section 9.1 lists an evaluation strip in the dock; this is
 * it, plus the lines behind the number, which is what makes it useful for
 * writing rather than only for watching.
 *
 * Analysis is **off** until the user turns it on, and off again when the pane
 * is hidden. An editor that quietly runs a chess engine at full tilt because a
 * dock happens to be open is a laptop that runs out of battery for no reason
 * the user can see.
 *
 * Searches run on Qt's worker pool. The embedded Python bridge serialises
 * interpreter access, while this panel keeps the GUI responsive and discards
 * replies for positions the author has already left.
 */
class EnginePanel : public QWidget
{
    Q_OBJECT

public:
    explicit EnginePanel(QWidget *parent = nullptr);
    ~EnginePanel() override;

    /** Whether the engine is being asked about positions at all. */
    bool isRunning() const { return m_running; }

    /** Re-read the settings after the setup dialog changed them. */
    void reloadSettings();

public slots:
    /** Look at this position, if analysis is on. */
    void setPosition(const QString &fen);

    /** Turn analysis on or off. */
    void setRunning(bool running);

signals:
    /** The user clicked a move in a line and wants to see it. */
    void positionRequested(const QString &fen);

    /** Show this in the status bar. */
    void statusMessage(const QString &message);

private slots:
    /** The debounce fired: ask the engine about the position we settled on. */
    void Analyse();

    /** Apply a result that finished off the UI thread, if it is still current. */
    void AnalysisFinished();

    /** Play the first move of a double-clicked line. */
    void PlayLine(QTreeWidgetItem *item, int column);

private:
    void BuildUi();
    void ShowUnavailable(const QString &reason);

    EngineSettings m_settings;

    QToolButton *m_toggle = nullptr;
    EvalBar *m_bar = nullptr;
    QLabel *m_summary = nullptr;
    QTreeWidget *m_lines = nullptr;
    QTimer *m_debounce = nullptr;
    QFutureWatcher<QString> *m_analysisWatcher = nullptr;

    QString m_fen;
    bool m_running = false;
    /** Set while a search is in flight, so a stray event cannot start a second. */
    bool m_searching = false;
    /** Invalidates a result when the user changes position or cancels. */
    quint64 m_requestSerial = 0;
    quint64 m_activeSerial = 0;
    QString m_activeFen;
};

#endif // ENGINEPANEL_H
