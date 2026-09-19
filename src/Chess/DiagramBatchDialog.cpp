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
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QProgressBar>
#include <QPushButton>
#include <QTimer>
#include <QTreeWidget>
#include <QVBoxLayout>

#include <algorithm>

#include "Chess/DiagramBatchDialog.h"
#include "Chess/DiagramOCRDialog.h"
#include "EmbedPython/ChessRoutines.h"

/** Columns in the list. */
enum {
    COLUMN_FILE = 0,
    COLUMN_CONFIDENCE,
    COLUMN_NOTES,
    COLUMN_SIZE
};

/** Where the row's whole reading is stashed, for the review dialog. */
static const int DETECTION_ROLE = Qt::UserRole + 1;
static const int RANK_ROLE = Qt::UserRole + 2;
static const int PATH_ROLE = Qt::UserRole + 3;
static const int CAPTION_ROLE = Qt::UserRole + 4;


DiagramBatchDialog::DiagramBatchDialog(const QList<Candidate> &candidates,
                                       QWidget *parent)
    : QDialog(parent),
      m_candidates(candidates)
{
    setWindowTitle(tr("Read All Diagrams"));
    setModal(true);
    BuildUi();

    connect(m_rows, &QTreeWidget::itemDoubleClicked,
            this, &DiagramBatchDialog::ReviewRow);
    connect(m_rows, &QTreeWidget::itemChanged,
            this, &DiagramBatchDialog::UpdateSummary);
}


DiagramBatchDialog::~DiagramBatchDialog()
{
    // A queued step would fire into a destroyed object. Nothing to wait for --
    // the reading runs on this thread, so there is none in flight.
    m_running = false;
}


void DiagramBatchDialog::BuildUi()
{
    m_rows = new QTreeWidget(this);
    m_rows->setColumnCount(4);
    m_rows->setHeaderLabels({tr("Image"), tr("Confidence"),
                             tr("Notes"), tr("Size")});
    m_rows->setRootIsDecorated(false);
    m_rows->setAlternatingRowColors(true);
    m_rows->setUniformRowHeights(true);
    m_rows->header()->setSectionResizeMode(COLUMN_FILE, QHeaderView::Stretch);
    m_rows->setToolTip(
        tr("Least certain first. Double-click a row to review and correct it."));

    m_progress = new QProgressBar(this);
    m_progress->setRange(0, m_candidates.count());
    m_progress->setValue(0);

    m_summary = new QLabel(this);
    m_summary->setWordWrap(true);

    m_scanButton = new QPushButton(tr("Read Diagrams"), this);

    QDialogButtonBox *buttons = new QDialogButtonBox(
        QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    buttons->button(QDialogButtonBox::Ok)->setText(tr("Replace Ticked"));
    buttons->addButton(m_scanButton, QDialogButtonBox::ActionRole);
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    connect(m_scanButton, &QPushButton::clicked,
            this, &DiagramBatchDialog::ToggleScan);

    QVBoxLayout *layout = new QVBoxLayout(this);
    layout->addWidget(m_rows, 1);
    layout->addWidget(m_progress);
    layout->addWidget(m_summary);
    layout->addWidget(buttons);

    resize(720, 520);
    UpdateSummary();
}


// --------------------------------------------------------------------------
// Scanning
// --------------------------------------------------------------------------

void DiagramBatchDialog::ToggleScan()
{
    if (m_running) {
        m_running = false;  // the queued step sees this and stops
        return;
    }

    m_rows->clear();
    m_next = 0;
    m_running = true;
    m_progress->setRange(0, m_candidates.count());
    m_progress->setValue(0);
    m_scanButton->setText(tr("Stop"));
    QTimer::singleShot(0, this, &DiagramBatchDialog::ScanStep);
}


void DiagramBatchDialog::ScanStep()
{
    if (!m_running || m_next >= m_candidates.count()) {
        OnScanFinished();
        return;
    }

    const Candidate &candidate = m_candidates.at(m_next);
    const int total = m_candidates.count();

    // Said before the work, not after it, so the bar names what is happening
    // rather than what already finished.
    m_progress->setFormat(tr("Reading %1 (%2 of %3)")
                              .arg(candidate.bookpath.section(QLatin1Char('/'), -1))
                              .arg(m_next + 1)
                              .arg(total));
    m_progress->setValue(m_next);

    const QJsonObject entry = ReadOne(candidate);
    ++m_next;
    m_progress->setValue(m_next);
    AddRow(entry);

    // Queued rather than looped, so the window repaints and Stop is handled
    // between images.
    QTimer::singleShot(0, this, &DiagramBatchDialog::ScanStep);
}


QJsonObject DiagramBatchDialog::ReadOne(const Candidate &candidate) const
{
    QJsonObject image;
    image["bookpath"] = candidate.bookpath;
    image["path"] = candidate.path;
    image["caption"] = candidate.caption;
    image["bytes"] = double(candidate.bytes);

    QJsonObject request;
    request["images"] = QJsonArray{image};
    request["orientation"] = QStringLiteral("auto");

    ChessRoutines routines;
    const QString reply = routines.ScanDiagramsInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));

    if (!ChessRoutines::ReplyIsOk(reply)) {
        QJsonObject failed;
        failed["bookpath"] = candidate.bookpath;
        failed["ok"] = false;
        failed["review_rank"] = -1.0;
        failed["bytes"] = double(candidate.bytes);
        failed["warnings"] = QJsonArray{ChessRoutines::ReplyError(reply)};
        return failed;
    }

    const QJsonArray entries = ChessRoutines::ReplyObject(reply)
                                   .value("scan").toObject()
                                   .value("entries").toArray();
    return entries.isEmpty() ? QJsonObject() : entries.first().toObject();
}


// --------------------------------------------------------------------------
// Showing what came back
// --------------------------------------------------------------------------

void DiagramBatchDialog::AddRow(const QJsonObject &entry)
{
    if (entry.isEmpty()) {
        return;  // an image that was skipped rather than read
    }

    const bool ok = entry.value("ok").toBool();
    const double rank = entry.value("review_rank").toDouble(-1.0);
    const QString bookpath = entry.value("bookpath").toString();

    QTreeWidgetItem *row = new QTreeWidgetItem();
    row->setText(COLUMN_FILE, bookpath.section(QLatin1Char('/'), -1));
    row->setToolTip(COLUMN_FILE, bookpath);
    row->setText(COLUMN_CONFIDENCE,
                 ok ? tr("%1%").arg(qRound(rank * 100)) : tr("not read"));
    row->setText(COLUMN_SIZE,
                 tr("%1 KB").arg(entry.value("bytes").toDouble() / 1024.0,
                                 0, 'f', 1));

    QStringList notes;
    const QJsonArray uncertain = entry.value("uncertain_squares").toArray();
    if (!uncertain.isEmpty()) {
        notes << tr("%n uncertain square(s)", "", uncertain.count());
    }
    if (!entry.value("repaired").toArray().isEmpty()) {
        notes << tr("corrected to be legal");
    }
    if (entry.value("orientation_source").toString() != QLatin1String("coordinates")) {
        notes << tr("orientation guessed");
    }
    const QJsonArray warnings = entry.value("warnings").toArray();
    if (!warnings.isEmpty()) {
        notes << warnings.first().toString();
    }
    row->setText(COLUMN_NOTES, notes.join(QStringLiteral("; ")));

    // Only a reading with nothing against it is ticked to begin with. A batch
    // that pre-ticks its doubtful cases is a batch that rewrites a book with
    // its own mistakes the moment someone presses the default button.
    row->setFlags(row->flags() | Qt::ItemIsUserCheckable);
    const bool clean = ok && !entry.value("needs_review").toBool();
    row->setCheckState(COLUMN_FILE, clean ? Qt::Checked : Qt::Unchecked);
    if (!ok) {
        row->setFlags(row->flags() & ~Qt::ItemIsUserCheckable);
    }

    row->setData(COLUMN_FILE, DETECTION_ROLE, entry);
    row->setData(COLUMN_FILE, RANK_ROLE, rank);
    for (const Candidate &candidate : m_candidates) {
        if (candidate.bookpath == bookpath) {
            row->setData(COLUMN_FILE, PATH_ROLE, candidate.path);
            row->setData(COLUMN_FILE, CAPTION_ROLE, candidate.caption);
            break;
        }
    }

    // Inserted in rank order as results arrive, rather than sorted at the end,
    // so the worst are on top the whole way through and a long scan can be
    // stopped as soon as it has shown what it was started to find out.
    int at = 0;
    while (at < m_rows->topLevelItemCount()
           && m_rows->topLevelItem(at)->data(COLUMN_FILE, RANK_ROLE).toDouble() <= rank) {
        ++at;
    }
    m_rows->insertTopLevelItem(at, row);
    UpdateSummary();
}


void DiagramBatchDialog::OnScanFinished()
{
    // Cancelling clears m_running before this runs, so what says the scan was
    // cut short is how far it got, not the flag.
    const bool stopped = m_next < m_candidates.count();
    m_running = false;
    m_scanButton->setText(tr("Read Diagrams"));
    m_progress->setFormat(
        stopped ? tr("Stopped after %n image(s)", "", m_next) : tr("%p%"));
    UpdateSummary();
}


void DiagramBatchDialog::UpdateSummary()
{
    int read = 0;
    int ticked = 0;
    int flagged = 0;
    double bytes = 0;

    for (int index = 0; index < m_rows->topLevelItemCount(); ++index) {
        QTreeWidgetItem *row = m_rows->topLevelItem(index);
        const QJsonObject entry =
            row->data(COLUMN_FILE, DETECTION_ROLE).toJsonObject();
        if (entry.value("ok").toBool()) {
            ++read;
        }
        if (entry.value("needs_review").toBool()) {
            ++flagged;
        }
        if (row->checkState(COLUMN_FILE) == Qt::Checked) {
            ++ticked;
            bytes += entry.value("bytes").toDouble();
        }
    }

    m_summary->setText(
        tr("%1 of %2 images read, %3 need a look. "
           "%4 ticked for replacement, freeing about %5 KB.")
            .arg(read)
            .arg(m_candidates.count())
            .arg(flagged)
            .arg(ticked)
            .arg(bytes / 1024.0, 0, 'f', 0));
}


void DiagramBatchDialog::ReviewRow(QTreeWidgetItem *item, int column)
{
    Q_UNUSED(column)
    if (item == nullptr) {
        return;
    }
    const QString path = item->data(COLUMN_FILE, PATH_ROLE).toString();
    if (path.isEmpty()) {
        return;
    }

    DiagramOCRDialog review(path, item->data(COLUMN_FILE, CAPTION_ROLE).toString(),
                            this);
    if (review.exec() != QDialog::Accepted) {
        return;
    }

    // A reviewed row is a settled row: the position is whatever the reviewer
    // left it as, it is ticked, and it no longer counts as needing a look.
    QJsonObject entry = item->data(COLUMN_FILE, DETECTION_ROLE).toJsonObject();
    entry["fen"] = review.fen();
    entry["ok"] = true;
    entry["needs_review"] = false;
    entry["uncertain_squares"] = QJsonArray();
    item->setData(COLUMN_FILE, DETECTION_ROLE, entry);
    item->setText(COLUMN_NOTES, tr("reviewed"));
    item->setText(COLUMN_CONFIDENCE, tr("checked"));
    item->setFlags(item->flags() | Qt::ItemIsUserCheckable);
    item->setCheckState(COLUMN_FILE,
                        review.replacesImage() ? Qt::Checked : Qt::Unchecked);
    UpdateSummary();
}


QList<DiagramBatchDialog::Accepted> DiagramBatchDialog::accepted() const
{
    QList<Accepted> chosen;
    for (int index = 0; index < m_rows->topLevelItemCount(); ++index) {
        QTreeWidgetItem *row = m_rows->topLevelItem(index);
        if (row->checkState(COLUMN_FILE) != Qt::Checked) {
            continue;
        }
        const QJsonObject entry =
            row->data(COLUMN_FILE, DETECTION_ROLE).toJsonObject();
        Accepted one;
        one.bookpath = entry.value("bookpath").toString();
        one.fen = entry.value("fen").toString();
        if (!one.fen.isEmpty()) {
            chosen << one;
        }
    }

    std::sort(chosen.begin(), chosen.end(),
              [](const Accepted &left, const Accepted &right) {
                  return left.bookpath < right.bookpath;
              });
    return chosen;
}
