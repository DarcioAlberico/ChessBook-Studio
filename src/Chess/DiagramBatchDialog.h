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
#ifndef DIAGRAMBATCHDIALOG_H
#define DIAGRAMBATCHDIALOG_H

#include <QDialog>
#include <QJsonObject>
#include <QList>
#include <QString>

class QLabel;
class QProgressBar;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;

/**
 * Read every diagram in the book, worst first.
 *
 * chessbook/SPEC.md section 6.5. The ordering is the feature: a list in book
 * order asks a reviewer to check two hundred diagrams to find the six that are
 * wrong, and nobody does that twice. Sorted by confidence, the six are at the
 * top and the job takes ten minutes.
 *
 * Nothing is rewritten without review. Ticking rows selects which diagrams to
 * replace with vector versions, and a row that was not looked at is not ticked
 * by default however confident the reading -- the caller gets a list of
 * accepted readings, and turning them into files is its business, not this
 * dialog's.
 *
 * One image is read per turn of the event loop, on the interface thread.
 *
 * A book of two hundred images takes around a minute, which is far past the
 * point where a frozen window reads as a crash, so the work has to be broken
 * up somehow. Doing it a step per event-loop turn rather than on a worker
 * thread keeps the embedded interpreter entered from one thread only, which is
 * what every other caller in Sigil does. Between images the window repaints,
 * the progress bar moves and Stop is handled; during one image -- under a
 * second -- it does not. That granularity is the one that matters here.
 */
class DiagramBatchDialog : public QDialog
{
    Q_OBJECT

public:
    /** One image to look at. */
    struct Candidate {
        QString bookpath;  ///< Where it lives in the book.
        QString path;      ///< Where it is on disk.
        QString caption;   ///< The text printed beside it, if the caller has it.
        qint64 bytes = 0;  ///< What it currently weighs.
    };

    /** One reading the reviewer accepted. */
    struct Accepted {
        QString bookpath;
        QString fen;
    };

    explicit DiagramBatchDialog(const QList<Candidate> &candidates,
                                QWidget *parent = nullptr);
    ~DiagramBatchDialog() override;

    /** The readings ticked for replacement, in book order. */
    QList<Accepted> accepted() const;

private slots:
    /** Start, or cancel a run in progress. */
    void ToggleScan();

    /** Read the next image and queue the one after it. */
    void ScanStep();

    /** Add one finished reading to the list, keeping the worst on top. */
    void AddRow(const QJsonObject &entry);

    /** The scan stopped, whether it finished or was cancelled. */
    void OnScanFinished();

    /** Open the full review dialog on the double-clicked row. */
    void ReviewRow(QTreeWidgetItem *item, int column);

    void UpdateSummary();

private:
    void BuildUi();

    /** Read one image across the bridge. */
    QJsonObject ReadOne(const Candidate &candidate) const;

    QList<Candidate> m_candidates;

    QTreeWidget *m_rows;
    QProgressBar *m_progress;
    QLabel *m_summary;
    QPushButton *m_scanButton;

    /** Which candidate the next step will read. */
    int m_next = 0;
    bool m_running = false;
};

#endif // DIAGRAMBATCHDIALOG_H
