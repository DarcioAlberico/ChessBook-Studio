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

#include <algorithm>

#include <QApplication>
#include <QDialogButtonBox>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QProgressDialog>
#include <QKeyEvent>
#include <QPushButton>
#include <QSpinBox>
#include <QTabWidget>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtConcurrent>

#include "Chess/BookSettingsWidget.h"
#include "Chess/PgnImportWizard.h"
#include "EmbedPython/ChessRoutines.h"

//: Which column is which in the game list.
enum Column {
    ColumnWhite = 0,
    ColumnBlack,
    ColumnResult,
    ColumnEvent,
    ColumnDate,
    ColumnEco,
    ColumnMoves,
    ColumnCount
};

//: The index of a game in the file, on its row.
static const int GameIndexRole = Qt::UserRole + 1;

//: Above this many games, ticking them all one at a time is not the point of
//: the dialog and the initial state is "none, tell me what you want".
static const int SELECT_ALL_LIMIT = 500;


PgnImportWizard::PgnImportWizard(const QString &path, QWidget *parent)
    : QDialog(parent),
      m_path(path),
      m_watcher(new QFutureWatcher<QJsonObject>(this)),
      m_progress(nullptr),
      m_tabs(nullptr),
      m_list(nullptr),
      m_counts(nullptr),
      m_player(nullptr),
      m_event(nullptr),
      m_eco(nullptr),
      m_minElo(nullptr),
      m_fromYear(nullptr),
      m_toYear(nullptr),
      m_settings(nullptr)
{
    setWindowTitle(tr("Import PGN — %1").arg(QFileInfo(path).fileName()));
    resize(900, 620);
    BuildUi();

    // Reading the headers of a large file takes seconds. Doing it here, on the
    // thread that draws the window, is the difference between a dialog that
    // opens and one that appears to have hung.
    m_progress = new QProgressDialog(
        tr("Reading %1...").arg(QFileInfo(path).fileName()),
        tr("Cancel"), 0, 0, this);
    m_progress->setWindowModality(Qt::WindowModal);
    m_progress->setMinimumDuration(400);

    connect(m_watcher, &QFutureWatcher<QJsonObject>::finished,
            this, &PgnImportWizard::OnParseFinished);
    connect(m_progress, &QProgressDialog::canceled, this, &QDialog::reject);

    m_watcher->setFuture(QtConcurrent::run([this]() { return ParseFile(); }));
}


PgnImportWizard::~PgnImportWizard()
{
    // The worker holds a `this` capture. Waiting is the only correct thing to
    // do here: cancelling a QtConcurrent::run is not possible, and letting the
    // dialog go while it runs is a use-after-free.
    if (m_watcher->isRunning()) {
        m_watcher->waitForFinished();
    }
}


void PgnImportWizard::keyPressEvent(QKeyEvent *event)
{
    // Enter in a filter applies the filter. Left to QDialog it would also press
    // Import, and replace the open book with every ticked game. A focused
    // button handles Enter itself and never gets here.
    if (event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) {
        event->accept();
        return;
    }
    QDialog::keyPressEvent(event);
}


void PgnImportWizard::BuildUi()
{
    m_tabs = new QTabWidget(this);

    // -- Games -------------------------------------------------------------
    m_list = new QTreeWidget(this);
    m_list->setRootIsDecorated(false);
    m_list->setAlternatingRowColors(true);
    m_list->setUniformRowHeights(true);   // the only way 5,000 rows scroll well
    m_list->setSortingEnabled(true);
    m_list->setSelectionMode(QAbstractItemView::ExtendedSelection);
    m_list->setHeaderLabels(QStringList()
                            << tr("White") << tr("Black") << tr("Result")
                            << tr("Event") << tr("Date") << tr("ECO")
                            << tr("Moves"));

    m_player = new QLineEdit(this);
    m_player->setPlaceholderText(tr("any part of either name"));
    m_event = new QLineEdit(this);
    m_eco = new QLineEdit(this);
    m_eco->setPlaceholderText(tr("B90, or just B"));

    m_minElo = new QSpinBox(this);
    m_minElo->setRange(0, 3500);
    m_minElo->setSingleStep(50);
    m_minElo->setSpecialValueText(tr("any"));
    m_minElo->setToolTip(tr("Both players must be at least this strong"));

    m_fromYear = new QSpinBox(this);
    m_fromYear->setRange(0, 2999);
    m_fromYear->setSpecialValueText(tr("any"));
    m_toYear = new QSpinBox(this);
    m_toYear->setRange(0, 2999);
    m_toYear->setSpecialValueText(tr("any"));

    QPushButton *apply = new QPushButton(tr("Apply"), this);
    QPushButton *clear = new QPushButton(tr("Clear"), this);

    QFormLayout *left = new QFormLayout();
    left->addRow(tr("Player:"), m_player);
    left->addRow(tr("Event:"), m_event);
    left->addRow(tr("ECO:"), m_eco);

    QFormLayout *right = new QFormLayout();
    right->addRow(tr("Minimum rating:"), m_minElo);
    right->addRow(tr("From year:"), m_fromYear);
    right->addRow(tr("To year:"), m_toYear);

    QHBoxLayout *filterRow = new QHBoxLayout();
    filterRow->addLayout(left, 1);
    filterRow->addLayout(right, 1);

    QHBoxLayout *filterButtons = new QHBoxLayout();
    filterButtons->addStretch();
    filterButtons->addWidget(clear);
    filterButtons->addWidget(apply);

    QVBoxLayout *filterLayout = new QVBoxLayout();
    filterLayout->addLayout(filterRow);
    filterLayout->addLayout(filterButtons);

    QGroupBox *filters = new QGroupBox(tr("Show only"), this);
    filters->setLayout(filterLayout);

    QPushButton *selectShown = new QPushButton(tr("Tick everything shown"), this);
    QPushButton *deselectShown = new QPushButton(tr("Untick everything shown"), this);
    m_counts = new QLabel(this);

    QHBoxLayout *selectionRow = new QHBoxLayout();
    selectionRow->addWidget(selectShown);
    selectionRow->addWidget(deselectShown);
    selectionRow->addStretch();
    selectionRow->addWidget(m_counts);

    QWidget *gamesPage = new QWidget(this);
    QVBoxLayout *gamesLayout = new QVBoxLayout(gamesPage);
    gamesLayout->addWidget(filters);
    gamesLayout->addWidget(m_list, 1);
    gamesLayout->addLayout(selectionRow);

    m_tabs->addTab(gamesPage, tr("&Games"));

    // -- Book --------------------------------------------------------------
    m_settings = new BookSettingsWidget(this);
    m_tabs->addTab(m_settings, tr("&Book"));

    QDialogButtonBox *buttons = new QDialogButtonBox(
        QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    buttons->button(QDialogButtonBox::Ok)->setText(tr("Import"));
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);

    QVBoxLayout *layout = new QVBoxLayout(this);
    layout->addWidget(m_tabs, 1);
    layout->addWidget(buttons);

    connect(apply, &QPushButton::clicked, this, &PgnImportWizard::ApplyFilters);
    connect(clear, &QPushButton::clicked, this, &PgnImportWizard::ClearFilters);
    connect(m_player, &QLineEdit::returnPressed, this, &PgnImportWizard::ApplyFilters);
    connect(m_event, &QLineEdit::returnPressed, this, &PgnImportWizard::ApplyFilters);
    connect(m_eco, &QLineEdit::returnPressed, this, &PgnImportWizard::ApplyFilters);
    connect(selectShown, &QPushButton::clicked, this, &PgnImportWizard::SelectShown);
    connect(deselectShown, &QPushButton::clicked, this, &PgnImportWizard::DeselectShown);
    connect(m_list, &QTreeWidget::itemChanged, this, &PgnImportWizard::UpdateCounts);
}


// --------------------------------------------------------------------------
// Reading the file
// --------------------------------------------------------------------------

QJsonObject PgnImportWizard::ParseFile()
{
    QFile file(m_path);
    if (!file.open(QIODevice::ReadOnly)) {
        QJsonObject failure;
        failure["ok"] = false;
        failure["error"] = tr("Could not read %1.").arg(m_path);
        return failure;
    }
    const QByteArray raw = file.readAll();
    file.close();

    QJsonObject request;
    // Raw bytes, not fromUtf8(): the core detects the encoding (UTF-8, BOM,
    // CP1252, CP1251) and a Windows-1251 Russian file decoded here as UTF-8
    // would reach it with its Cyrillic already replaced by U+FFFD.
    request["bytes_base64"] = QString::fromLatin1(raw.toBase64());
    request["path"] = m_path;
    // Headers only. A 5,000-game file is megabytes of movetext and none of it
    // is needed to decide which games to keep; it is read again, for the
    // chosen games alone, when the book is built.
    request["headers_only"] = true;

    ChessRoutines routines;
    const QString reply = routines.ParsePgnInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    return ChessRoutines::ReplyObject(reply);
}


void PgnImportWizard::OnParseFinished()
{
    m_progress->reset();

    const QJsonObject reply = m_watcher->result();
    if (!reply.value("ok").toBool(false)) {
        QMessageBox::warning(this, tr("Import PGN"),
                             reply.value("error").toString());
        reject();   // there is nothing here to choose between
        return;
    }

    const QJsonObject report = reply.value("report").toObject();
    m_games = report.value("games").toArray();
    if (m_games.isEmpty()) {
        QMessageBox::information(
            this, tr("Import PGN"),
            tr("No games were found in %1.").arg(QFileInfo(m_path).fileName()));
        reject();
        return;
    }

    const QJsonArray issues = report.value("issues").toArray();
    if (!issues.isEmpty()) {
        // Reported as a line under the list rather than a modal: a file with
        // twelve unreadable games out of nine thousand is a file to import,
        // not a dialog to dismiss.
        m_counts->setToolTip(
            tr("%1 problem(s) were found while reading the file.")
                .arg(issues.size()));
    }

    PopulateGames();
}


void PgnImportWizard::PopulateGames()
{
    m_list->setSortingEnabled(false);
    m_list->setUpdatesEnabled(false);

    // Below the limit, everything starts ticked: a small file was opened to be
    // turned into a book, not to be picked over. Above it, nothing is, because
    // 9,000 games is a database being searched.
    const bool tickAll = m_games.size() <= SELECT_ALL_LIMIT;

    QList<QTreeWidgetItem *> rows;
    rows.reserve(m_games.size());
    for (int index = 0; index < m_games.size(); ++index) {
        const QJsonObject headers =
            m_games.at(index).toObject().value("headers").toObject();

        QTreeWidgetItem *row = new QTreeWidgetItem();
        row->setText(ColumnWhite,  headers.value("White").toString());
        row->setText(ColumnBlack,  headers.value("Black").toString());
        row->setText(ColumnResult, headers.value("Result").toString());
        row->setText(ColumnEvent,  headers.value("Event").toString());
        row->setText(ColumnDate,   headers.value("Date").toString());
        row->setText(ColumnEco,    headers.value("ECO").toString());

        const int plies = m_games.at(index).toObject().value("ply_count").toInt();
        row->setText(ColumnMoves, QString::number((plies + 1) / 2));
        row->setTextAlignment(ColumnMoves, Qt::AlignRight | Qt::AlignVCenter);

        row->setData(0, GameIndexRole, index);
        row->setCheckState(ColumnWhite,
                           tickAll ? Qt::Checked : Qt::Unchecked);
        rows.append(row);
    }
    m_list->addTopLevelItems(rows);

    for (int column = 0; column < ColumnCount; ++column) {
        m_list->resizeColumnToContents(column);
    }
    m_list->setUpdatesEnabled(true);
    m_list->setSortingEnabled(true);
    UpdateCounts();
}


// --------------------------------------------------------------------------
// Filtering
// --------------------------------------------------------------------------

void PgnImportWizard::ApplyFilters()
{
    for (int row = 0; row < m_list->topLevelItemCount(); ++row) {
        QTreeWidgetItem *item = m_list->topLevelItem(row);
        const int index = item->data(0, GameIndexRole).toInt();
        const QJsonObject headers =
            m_games.at(index).toObject().value("headers").toObject();
        item->setHidden(!Matches(headers));
    }
    UpdateCounts();
}


void PgnImportWizard::ClearFilters()
{
    m_player->clear();
    m_event->clear();
    m_eco->clear();
    m_minElo->setValue(0);
    m_fromYear->setValue(0);
    m_toYear->setValue(0);
    ApplyFilters();
}


bool PgnImportWizard::Matches(const QJsonObject &headers) const
{
    const QString player = m_player->text().trimmed();
    if (!player.isEmpty()) {
        const bool hit =
            headers.value("White").toString().contains(player, Qt::CaseInsensitive) ||
            headers.value("Black").toString().contains(player, Qt::CaseInsensitive);
        if (!hit) {
            return false;
        }
    }

    const QString event = m_event->text().trimmed();
    if (!event.isEmpty() &&
        !headers.value("Event").toString().contains(event, Qt::CaseInsensitive)) {
        return false;
    }

    const QString eco = m_eco->text().trimmed();
    // A prefix, so "B" is the whole Sicilian volume and "B90" one opening.
    if (!eco.isEmpty() &&
        !headers.value("ECO").toString().startsWith(eco, Qt::CaseInsensitive)) {
        return false;
    }

    if (m_minElo->value() > 0) {
        // Both players, not either: "games between strong players" is what the
        // filter is for, and either-of would keep every simul game a
        // grandmaster ever played.
        const int white = headers.value("WhiteElo").toString().toInt();
        const int black = headers.value("BlackElo").toString().toInt();
        if (white < m_minElo->value() || black < m_minElo->value()) {
            return false;
        }
    }

    const int year = YearOf(headers.value("Date").toString());
    if (m_fromYear->value() > 0 && (year == 0 || year < m_fromYear->value())) {
        return false;
    }
    if (m_toYear->value() > 0 && (year == 0 || year > m_toYear->value())) {
        return false;
    }

    return true;
}


int PgnImportWizard::YearOf(const QString &date)
{
    // PGN dates are YYYY.MM.DD with `?` for anything unknown, so the year is
    // the leading four characters when they are digits and nothing otherwise.
    if (date.length() < 4) {
        return 0;
    }
    bool ok = false;
    const int year = date.left(4).toInt(&ok);
    return ok ? year : 0;
}


// --------------------------------------------------------------------------
// Selection
// --------------------------------------------------------------------------

void PgnImportWizard::SelectShown()
{
    for (int row = 0; row < m_list->topLevelItemCount(); ++row) {
        QTreeWidgetItem *item = m_list->topLevelItem(row);
        if (!item->isHidden()) {
            item->setCheckState(ColumnWhite, Qt::Checked);
        }
    }
}


void PgnImportWizard::DeselectShown()
{
    for (int row = 0; row < m_list->topLevelItemCount(); ++row) {
        QTreeWidgetItem *item = m_list->topLevelItem(row);
        if (!item->isHidden()) {
            item->setCheckState(ColumnWhite, Qt::Unchecked);
        }
    }
}


void PgnImportWizard::UpdateCounts()
{
    int shown = 0;
    int ticked = 0;
    for (int row = 0; row < m_list->topLevelItemCount(); ++row) {
        QTreeWidgetItem *item = m_list->topLevelItem(row);
        if (!item->isHidden()) {
            ++shown;
        }
        if (item->checkState(ColumnWhite) == Qt::Checked) {
            ++ticked;
        }
    }
    // Ticked is over the whole file, not over what is shown: a filter narrows
    // the view and must not look as though it discarded a selection.
    m_counts->setText(tr("%1 of %2 shown · %3 will be imported")
                          .arg(shown)
                          .arg(m_list->topLevelItemCount())
                          .arg(ticked));
}


// --------------------------------------------------------------------------
// Results
// --------------------------------------------------------------------------

QList<int> PgnImportWizard::selectedGames() const
{
    QList<int> chosen;
    for (int row = 0; row < m_list->topLevelItemCount(); ++row) {
        QTreeWidgetItem *item = m_list->topLevelItem(row);
        if (item->checkState(ColumnWhite) == Qt::Checked) {
            chosen.append(item->data(0, GameIndexRole).toInt());
        }
    }
    // In file order, whatever the list is sorted by. Sorting the view is a way
    // to find a game; it is not a decision about the order of the book.
    std::sort(chosen.begin(), chosen.end());
    return chosen;
}


QJsonObject PgnImportWizard::bookSpec() const
{
    return m_settings->spec();
}
