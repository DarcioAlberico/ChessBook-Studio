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
#ifndef ENGINESETTINGS_H
#define ENGINESETTINGS_H

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QSpinBox;

/**
 * Which engine to run and how hard to make it work.
 *
 * Lives in the application's settings rather than in the book: an engine is a
 * property of this computer, and a book carried to another machine that named
 * a path under somebody else's home directory would be worse than one that
 * named nothing.
 */
struct EngineSettings {
    /** Empty means "whatever discovery finds", which is the usual case. */
    QString path;
    QStringList args;

    int threads = 0;       ///< 0 leaves the engine's own default alone
    int hashMb = 0;        ///< same
    int multipv = 3;       ///< lines shown in the chess pane

    /** How long one position gets. Separate figures because they are
     *  different questions: the pane must answer between keystrokes, and a
     *  whole-game run is allowed to be slow and is cancellable. */
    int panelMovetimeMs = 300;
    int gameMovetimeMs = 500;

    /** Analyse variations as well as the main line when reviewing a game. */
    bool includeVariations = true;

    static EngineSettings load();
    void save() const;

    /** The ``options`` object every engine call takes. */
    QJsonObject optionsJson() const;

    /** The ``limit`` object, for one of the two budgets above. */
    static QJsonObject limitJson(int movetimeMs);
};


/**
 * Choose an engine and say how hard to work it.
 *
 * The list is filled by asking the core what this machine has, so a user who
 * installed Stockfish with a package manager finds it already selected and
 * never types a path. The path box is still there, because the machines where
 * that fails are exactly the ones where a chooser without a path box is
 * useless.
 */
class EngineSetupDialog : public QDialog
{
    Q_OBJECT

public:
    explicit EngineSetupDialog(QWidget *parent = nullptr);

    /** What the user settled on. Only meaningful after ``Accepted``. */
    EngineSettings settings() const { return m_settings; }

private slots:
    void Browse();
    void Rescan();
    void Test();
    void OnEngineChosen(int index);
    void OnAccepted();

private:
    void BuildUi();

    /** Ask the core what is installed and fill the chooser. */
    void LoadEngines(bool rescan);

    /** The path the dialog would use: the chosen entry, or what was typed. */
    QString CurrentPath() const;

    /** The stored arguments, if they still belong to *path*. */
    QJsonArray ArgumentsFor(const QString &path) const;

    EngineSettings m_settings;

    QComboBox *m_engines = nullptr;
    QLineEdit *m_path = nullptr;
    QLabel *m_status = nullptr;
    QSpinBox *m_threads = nullptr;
    QSpinBox *m_hash = nullptr;
    QSpinBox *m_multipv = nullptr;
    QSpinBox *m_panelTime = nullptr;
    QSpinBox *m_gameTime = nullptr;
    QCheckBox *m_variations = nullptr;
};

#endif // ENGINESETTINGS_H
