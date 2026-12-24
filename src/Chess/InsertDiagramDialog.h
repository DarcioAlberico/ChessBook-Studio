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
#ifndef INSERTDIAGRAMDIALOG_H
#define INSERTDIAGRAMDIALOG_H

#include <QDialog>
#include <QJsonObject>
#include <QString>

class BoardWidget;
class QCheckBox;
class QComboBox;
class QDoubleSpinBox;
class QLabel;
class QLineEdit;
class QPlainTextEdit;
class QTimer;

/**
 * Build a position and see the diagram it will produce before inserting it.
 *
 * Replaces the Phase 1 plugin. The difference that matters is the preview: the
 * plugin drew its own picture of the position, so what you approved and what
 * the book got were two renderings that agreed by construction and could stop
 * agreeing. Here the preview *is* the diagram -- the same SVG, from the same
 * renderer, that gets written into the book -- so what you see is what ships.
 *
 * The rendered size is also shown, because the only surprise a vector diagram
 * has left is being unexpectedly large, and a book with three hundred of them
 * notices.
 */
class InsertDiagramDialog : public QDialog
{
    Q_OBJECT

public:
    /**
     * @param fen The position to open on -- normally whatever the chess dock
     *            is showing, so "insert the position I am looking at" is one
     *            click.
     */
    explicit InsertDiagramDialog(const QString &fen, QWidget *parent = nullptr);

    /** The position as accepted. */
    QString fen() const;

    /** The rendered diagram: the exact bytes to write into the book. */
    QString svg() const { return m_svg; }

    /** Content-addressed name for the SVG, so the same diagram is one file. */
    QString cacheKey() const { return m_cacheKey; }

    /** The alt text, generated from the position by the core. */
    QString altText() const { return m_altText; }

    /** The render options as chosen, for `chess/project.json` to remember. */
    QJsonObject options() const;

public slots:
    void accept() override;

protected:
    void keyPressEvent(QKeyEvent *event) override;

private slots:
    /** Something changed: schedule a re-render. */
    void ScheduleRender();

    /** Render the position with the current options and show the result. */
    void Render();

    void OnFenEdited();
    void OnBoardChanged(const QString &fen);
    void PasteFen();
    void ResetPosition();
    void ClearPosition();

private:
    void BuildUi();
    void ConnectSignals();

    /** Report a problem in the dialog rather than in a second window. */
    void ShowProblem(const QString &message);

    BoardWidget *m_board;
    QLineEdit *m_fenField;
    QLabel *m_preview;
    QLabel *m_status;

    QDoubleSpinBox *m_size;
    QComboBox *m_orientation;
    QComboBox *m_border;
    QCheckBox *m_coordinates;
    QCheckBox *m_marker;
    QLineEdit *m_caption;

    QTimer *m_renderTimer;

    QString m_svg;
    QString m_cacheKey;
    QString m_altText;

    /** Set while the board and the FEN field are updating each other. */
    bool m_syncing;
};

#endif // INSERTDIAGRAMDIALOG_H
