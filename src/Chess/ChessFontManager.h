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
#ifndef CHESSFONTMANAGER_H
#define CHESSFONTMANAGER_H

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>

class QLabel;
class QListWidget;
class QPlainTextEdit;
class QPushButton;
class QTextBrowser;

/**
 * Which chess fonts this installation knows, and whether they will work.
 *
 * A font-mode diagram fails in a way that looks like a bug in the generator:
 * the page renders, the board is the right shape, and every square is a
 * letter. There are only three reasons -- no profile, no font on this machine,
 * or a font that is here and not redistributable -- and this dialog answers
 * all three in one list.
 *
 * The licence column is the one that matters before publishing. It reports
 * what the profile records, and a profile that records nothing says so rather
 * than staying blank: "unverified" is a fact about the profile, not a claim
 * about the font, and it is the difference between an author who knows to
 * check and one who ships.
 *
 * Deriving a *new* profile is not done here. That means rasterising every
 * glyph in a font and matching it against templates, then having a human
 * confirm the result -- it is `chessbook/tools/derive_font_profile.py`, and
 * this dialog says so rather than starting a job it cannot finish.
 */
class ChessFontManager : public QDialog
{
    Q_OBJECT

public:
    explicit ChessFontManager(QWidget *parent = nullptr);

    /** The profile identifier selected when the dialog closed. */
    QString selectedProfile() const;

private slots:
    void SelectionChanged();
    void Refresh();
    void OpenProfileFolder();

private:
    void BuildUi();

    /** Render the sample position in the selected profile. */
    void ShowSample(const QJsonObject &profile);

    QListWidget *m_list;
    QLabel *m_summary;
    QLabel *m_licence;
    QTextBrowser *m_sample;
    QLabel *m_status;
    QPushButton *m_openFolder;

    QJsonArray m_profiles;
    QString m_userDir;
};

#endif // CHESSFONTMANAGER_H
