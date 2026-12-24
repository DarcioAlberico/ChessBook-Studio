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
#ifndef PGNIMPORTWIZARD_H
#define PGNIMPORTWIZARD_H

#include <QDialog>
#include <QFutureWatcher>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>

class BookSettingsWidget;
class QLabel;
class QLineEdit;
class QProgressDialog;
class QPushButton;
class QSpinBox;
class QTabWidget;
class QTreeWidget;
class QTreeWidgetItem;

/**
 * Choose which games from a PGN become a book, and what the book looks like.
 *
 * The file is read once, headers only. A 5,000-game PGN is several megabytes
 * of movetext and none of it is needed to decide which games to keep -- the
 * bridge has a ``headers_only`` mode for exactly this, and using it is the
 * difference between a wizard that opens and one that appears to hang. The
 * movetext is read again, for the chosen games only, when the book is built.
 *
 * Even reading the headers takes seconds on a large file, so it happens on a
 * worker thread behind a cancellable progress dialog rather than on the one
 * drawing the window.
 *
 * Filters narrow what is *shown*; the ticks decide what is *taken*. Keeping
 * those separate matters: narrowing to "Kasparov" and then to "1985" must not
 * silently drop the games ticked under the first filter.
 */
class PgnImportWizard : public QDialog
{
    Q_OBJECT

public:
    explicit PgnImportWizard(const QString &path, QWidget *parent = nullptr);
    ~PgnImportWizard() override;

    /** Indexes into the file of the games to build, in file order. */
    QList<int> selectedGames() const;

    /** The book settings, in the shape `chess/project.json` uses. */
    QJsonObject bookSpec() const;

    /** True when the file was read and had games in it. */
    bool hasGames() const { return !m_games.isEmpty(); }

protected:
    void keyPressEvent(QKeyEvent *event) override;

private slots:
    void OnParseFinished();
    void ApplyFilters();
    void ClearFilters();
    void SelectShown();
    void DeselectShown();
    void UpdateCounts();

private:
    void BuildUi();
    void PopulateGames();

    /** Read the file and parse it. Runs on a worker thread. */
    QJsonObject ParseFile();

    /** Does this game pass the filters as they stand? */
    bool Matches(const QJsonObject &headers) const;

    /** The year in a PGN date tag, or 0 when there is not one. */
    static int YearOf(const QString &date);

    QString m_path;
    QJsonArray m_games;

    QFutureWatcher<QJsonObject> *m_watcher;
    QProgressDialog *m_progress;

    QTabWidget *m_tabs;
    QTreeWidget *m_list;
    QLabel *m_counts;

    QLineEdit *m_player;
    QLineEdit *m_event;
    QLineEdit *m_eco;
    QSpinBox *m_minElo;
    QSpinBox *m_fromYear;
    QSpinBox *m_toYear;

    BookSettingsWidget *m_settings;
};

#endif // PGNIMPORTWIZARD_H
