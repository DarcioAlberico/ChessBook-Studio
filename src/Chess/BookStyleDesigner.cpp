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

#include <QDialogButtonBox>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QPushButton>
#include <QSplitter>
#include <QTextBrowser>
#include <QTimer>
#include <QVBoxLayout>

#include "Chess/BookSettingsWidget.h"
#include "Chess/BookStyleDesigner.h"
#include "EmbedPython/ChessRoutines.h"

//: Long enough that dragging a size spinner does not build a book per step.
static const int RENDER_DELAY_MS = 250;

//: Shown when the book carries no PGN of its own. Short, annotated, with a
//: variation and a diagram request, because those are the four things the
//: templates differ in and a sample without them shows nothing.
static const char *FALLBACK_PGN =
    "[Event \"Sample\"]\n"
    "[Site \"?\"]\n"
    "[Date \"1956.10.17\"]\n"
    "[Round \"8\"]\n"
    "[White \"Byrne, Donald\"]\n"
    "[Black \"Fischer, Robert James\"]\n"
    "[Result \"0-1\"]\n"
    "[ECO \"D92\"]\n"
    "\n"
    "1. Nf3 Nf6 2. c4 g6 3. Nc3 Bg7 4. d4 O-O 5. Bf4 d5 6. Qb3 dxc4 7. Qxc4 c6\n"
    "8. e4 Nbd7 9. Rd1 Nb6 10. Qc5 Bg4 11. Bg5 $2 {[#] A natural move that "
    "loses the game.} (11. Be2 $1 Nfd7 12. Qa3 {holds everything together.})\n"
    "11... Na4 $3 {The move that made the game famous.} 12. Qa3 Nxc3 "
    "13. bxc3 Nxe4 0-1\n";


BookStyleDesigner::BookStyleDesigner(const QJsonObject &spec,
                                     const QString &sample_pgn,
                                     QWidget *parent)
    : QDialog(parent),
      m_settings(nullptr),
      m_sample(nullptr),
      m_status(nullptr),
      m_renderTimer(new QTimer(this)),
      m_pgn(sample_pgn.trimmed().isEmpty()
                ? QString::fromUtf8(FALLBACK_PGN)
                : sample_pgn)
{
    setWindowTitle(tr("Book Style"));
    resize(1000, 700);
    BuildUi();

    m_renderTimer->setSingleShot(true);
    m_renderTimer->setInterval(RENDER_DELAY_MS);
    connect(m_renderTimer, &QTimer::timeout, this, &BookStyleDesigner::Render);

    if (!spec.isEmpty()) {
        m_settings->setSpec(spec);
    }
    connect(m_settings, &BookSettingsWidget::settingsChanged,
            this, &BookStyleDesigner::ScheduleRender);

    if (!m_settings->isUsable()) {
        m_status->setText(
            tr("The chess core could not be reached: %1")
                .arg(m_settings->problem()));
        return;
    }
    Render();
}


void BookStyleDesigner::BuildUi()
{
    m_settings = new BookSettingsWidget(this);

    m_sample = new QTextBrowser(this);
    m_sample->setOpenExternalLinks(false);
    m_sample->setOpenLinks(false);
    // The sample is here to show typography: where a move line breaks, how a
    // variation nests, how a figurine sits among letters. Narrower than this
    // it shows a typography the book will not have -- every line breaking,
    // words splitting mid-syllable -- which is worse than showing nothing,
    // because it is read as the design's own doing.
    m_sample->setMinimumWidth(340);

    m_status = new QLabel(this);
    m_status->setWordWrap(true);

    QWidget *right = new QWidget(this);
    QVBoxLayout *rightLayout = new QVBoxLayout(right);
    rightLayout->setContentsMargins(0, 0, 0, 0);
    rightLayout->addWidget(new QLabel(tr("Sample page"), this));
    rightLayout->addWidget(m_sample, 1);
    rightLayout->addWidget(m_status);

    QSplitter *splitter = new QSplitter(Qt::Horizontal, this);
    splitter->addWidget(m_settings);
    splitter->addWidget(right);
    splitter->setStretchFactor(0, 3);
    splitter->setStretchFactor(1, 2);
    // Stretch factors alone left the sample a sliver. They only divide the
    // space *left over* once each side has its size hint, and the settings
    // form -- four group boxes of combo boxes -- asks for nearly all of it.
    // An explicit split is the only thing that gives the sample a share.
    splitter->setSizes({560, 440});

    QDialogButtonBox *buttons = new QDialogButtonBox(
        QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    buttons->button(QDialogButtonBox::Ok)->setText(tr("Apply and rebuild"));
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);

    QVBoxLayout *layout = new QVBoxLayout(this);
    layout->addWidget(splitter, 1);
    layout->addWidget(buttons);
}


QJsonObject BookStyleDesigner::spec() const
{
    return m_settings->spec();
}


void BookStyleDesigner::ScheduleRender()
{
    m_renderTimer->start();
}


void BookStyleDesigner::Render()
{
    // One game, on one page: the sample shows a design, not a book.
    QJsonObject request;
    request["text"] = m_pgn;
    request["spec"] = m_settings->spec();

    ChessRoutines routines;
    const QString reply = routines.SamplePage(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        m_status->setText(ChessRoutines::ReplyError(reply));
        return;
    }
    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    const QString problem = result.value("problem").toString();
    if (!problem.isEmpty()) {
        m_status->setText(problem == QLatin1String("no_game")
                              ? tr("The sample game could not be read.")
                              : tr("The sample produced no page."));
        return;
    }

    // QTextBrowser understands a subset of CSS -- no @font-face, no grid --
    // so the sample shows the typography and the structure faithfully and the
    // finer layout approximately. That is the right trade for a control that
    // has to redraw while a spinner is being dragged; the real page is one
    // rebuild away in Preview.
    //
    // The core leaves the diagram images out: their `src` points into a book
    // that exists only in memory, and QTextBrowser would paint a missing-image
    // icon where the board goes.
    m_sample->document()->setDefaultStyleSheet(result.value("stylesheet").toString());
    m_sample->setHtml(result.value("page").toString());

    const QJsonArray warnings = result.value("warnings").toArray();
    if (!warnings.isEmpty()) {
        QStringList lines;
        for (const QJsonValue &value : warnings) {
            lines << value.toString();
        }
        m_status->setText(lines.join(QLatin1Char('\n')));
    } else {
        m_status->setText(
            tr("Approximate: the sample shows the typography, Preview shows "
               "the page."));
    }
}
