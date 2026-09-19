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
#ifndef BOOKSETTINGSWIDGET_H
#define BOOKSETTINGSWIDGET_H

#include <QHash>
#include <QStringList>
#include <QJsonObject>
#include <QString>
#include <QWidget>

class QCheckBox;
class QComboBox;
class QDoubleSpinBox;
class QLabel;
class QLineEdit;
class QSpinBox;

/**
 * Every setting that decides what a book looks like, in one widget.
 *
 * Used by both the import wizard, where it says what to build, and the book
 * style designer, where it says what to rebuild. There is one of these rather
 * than two because a setting that exists in one dialog and not the other is a
 * setting an author cannot change after importing.
 *
 * The lists it offers -- templates, indexes, diagram modes, notation
 * languages, font profiles -- are asked of the core rather than written here.
 * A template added to the core is offered by this widget without anyone
 * touching this file, and cannot end up in a list that is right on the day it
 * was written and wrong a month later.
 */
class BookSettingsWidget : public QWidget
{
    Q_OBJECT

public:
    explicit BookSettingsWidget(QWidget *parent = nullptr);

    /** The settings, in the shape `chess/project.json` uses. */
    QJsonObject spec() const;

    /** Show an existing project's settings. Unknown keys are left alone. */
    void setSpec(const QJsonObject &spec);

    /** True when the core answered and the lists are real. */
    bool isUsable() const { return m_usable; }

    /** Why the core could not be reached, when it could not. */
    QString problem() const { return m_problem; }

signals:
    /** Any setting changed. The designer re-renders its sample on this. */
    void settingsChanged();

private slots:
    void UpdateEnabledState();

private:
    void BuildUi();
    void LoadOptions();
    void ConnectSignals();

    /** Select the entry whose data is *value*, if there is one. */
    static void Select(QComboBox *box, const QString &value);

    QLineEdit *m_title;
    QLineEdit *m_author;
    QComboBox *m_language;

    QComboBox *m_template;
    QLabel *m_templateNote;

    QComboBox *m_notation;
    QCheckBox *m_figurine;
    QCheckBox *m_figurineFont;
    QComboBox *m_castling;

    QComboBox *m_diagramMode;
    QDoubleSpinBox *m_diagramSize;
    QComboBox *m_orientation;
    QCheckBox *m_coordinates;
    QSpinBox *m_autoEvery;
    QComboBox *m_fontProfile;
    QCheckBox *m_embedFont;
    QCheckBox *m_translationMode;

    QComboBox *m_chapterMode;
    QComboBox *m_chapterHeader;
    QSpinBox *m_chapterSize;

    QHash<QString, QCheckBox *> m_indexes;

    /**
     * The index kinds in the order the core lists them, which is the order
     * they appear in the book. A QHash would hand them back in whatever order
     * it liked and a rebuild would reshuffle the indexes for no reason.
     */
    QStringList m_indexOrder;

    QComboBox *m_classifyEco;
    QCheckBox *m_keepSource;

    /** Template defaults, so the note can say what a template would do. */
    QHash<QString, QJsonObject> m_templateInfo;

    bool m_usable;
    QString m_problem;
};

#endif // BOOKSETTINGSWIDGET_H
