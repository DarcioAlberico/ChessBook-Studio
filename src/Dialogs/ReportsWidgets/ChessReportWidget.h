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
#ifndef CHESSREPORTWIDGET_H
#define CHESSREPORTWIDGET_H

#include <QJsonObject>
#include <QSharedPointer>
#include <QString>

#include "BookManipulation/Book.h"
#include "Dialogs/ReportsWidgets/ReportsWidget.h"

class QLabel;
class QLineEdit;
class QSortFilterProxyModel;
class QStandardItemModel;
class QTabWidget;
class QTableView;

/**
 * What is actually in this book, in chess terms.
 *
 * The four inventories of chessbook/SPEC.md section 8.2 -- games, diagrams,
 * notation, chess fonts -- in one entry rather than four. They come from one
 * pass over the book and are read together far more often than apart: the
 * question is usually "why is this book forty megabytes", and the answer is
 * spread across the diagram and font tables.
 *
 * The counting is all in ``sigil_chess.report``, where it is under test. This
 * class asks and draws.
 */
class ChessReportWidget : public ReportsWidget
{
    Q_OBJECT

public:
    ChessReportWidget();

    void CreateReport(QSharedPointer<Book> book) override;

signals:
    void OpenFileRequest(QString bookpath, int line, int position);

    //: Declared because Reports connects it on every widget it holds. Never
    //: emitted here: no row in these tables is an action that finishes.
    void CloseDialog();

private slots:
    void FilterChanged(const QString &text);
    void DoubleClicked(const QModelIndex &index);
    void Save();

public:
    /**
     * One table and the two models behind it.
     *
     * Public so the file-scope helper that builds one can name it. All four
     * sections are the same thing with different columns, and four
     * near-identical constructors is how a column list ends up out of step
     * with the code that fills it.
     */
    struct Section {
        QTableView *view;
        QStandardItemModel *model;
        QSortFilterProxyModel *proxy;
    };

private:
    void BuildUi();

    /** Ask the core. Returns an empty object and sets m_problem on failure. */
    QJsonObject AskForReport(QSharedPointer<Book> book);

    void FillGames(const QJsonObject &report);
    void FillDiagrams(const QJsonObject &report);
    void FillNotation(const QJsonObject &report);
    void FillFonts(const QJsonObject &report);

    /** The table on the visible tab, whichever that is. */
    QTableView *CurrentTable() const;

    Section m_games;
    Section m_diagrams;
    Section m_notation;
    Section m_fonts;

    QTabWidget *m_tabs;
    QLineEdit *m_filter;
    QLabel *m_summary;

    QString m_problem;
    QString m_lastDirSaved;
};

#endif // CHESSREPORTWIDGET_H
