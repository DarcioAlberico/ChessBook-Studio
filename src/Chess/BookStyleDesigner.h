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
#ifndef BOOKSTYLEDESIGNER_H
#define BOOKSTYLEDESIGNER_H

#include <QDialog>
#include <QJsonObject>
#include <QString>

class BookSettingsWidget;
class QLabel;
class QTextBrowser;
class QTimer;

/**
 * Change how the book looks, and see it before rebuilding.
 *
 * Every setting here is one the whole book is rebuilt around, and a rebuild of
 * a large book takes minutes. Choosing a template blind and finding out
 * afterwards is the difference between trying four and settling for the first.
 *
 * The sample is built from one real game out of the book, through the same
 * pipeline that will build the rest of it. A mock-up would be quicker and
 * would be showing something other than the answer.
 */
class BookStyleDesigner : public QDialog
{
    Q_OBJECT

public:
    /**
     * @param spec The book's current settings, from `chess/project.json`.
     * @param sample_pgn One game to typeset as the sample. The book's first,
     *                   normally. Empty falls back to a built-in game, so the
     *                   dialog still works on a book with no PGN inside it.
     */
    BookStyleDesigner(const QJsonObject &spec, const QString &sample_pgn,
                      QWidget *parent = nullptr);

    /** The settings as accepted. */
    QJsonObject spec() const;

private slots:
    void ScheduleRender();
    void Render();

private:
    void BuildUi();

    BookSettingsWidget *m_settings;
    QTextBrowser *m_sample;
    QLabel *m_status;
    QTimer *m_renderTimer;

    QString m_pgn;
};

#endif // BOOKSTYLEDESIGNER_H
