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

#include <QFileDialog>
#include <QFileInfo>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QLocale>
#include <QPushButton>
#include <QSortFilterProxyModel>
#include <QStandardItemModel>
#include <QTabWidget>
#include <QTableView>
#include <QTextStream>
#include <QVBoxLayout>

#include "BookManipulation/FolderKeeper.h"
#include "Dialogs/ReportsWidgets/ChessReportWidget.h"
#include "EmbedPython/ChessRoutines.h"
#include "ResourceObjects/HTMLResource.h"
#include "ResourceObjects/TextResource.h"

//: The book path a row points at, so double-clicking opens the right file.
static const int BookPathRole = Qt::UserRole + 1;


static QString HumanBytes(qint64 bytes)
{
    if (bytes <= 0) {
        return QStringLiteral("—");
    }
    return QLocale().formattedDataSize(bytes, 1, QLocale::DataSizeTraditionalFormat);
}


ChessReportWidget::ChessReportWidget()
    : m_tabs(nullptr), m_filter(nullptr), m_summary(nullptr)
{
    // The Reports dialog lists its widgets by window title.
    setWindowTitle(tr("Chess"));
    BuildUi();
}


static ChessReportWidget::Section MakeSection(QWidget *parent,
                                              const QStringList &headers)
{
    QStandardItemModel *model = new QStandardItemModel(parent);
    model->setHorizontalHeaderLabels(headers);

    QSortFilterProxyModel *proxy = new QSortFilterProxyModel(parent);
    proxy->setSourceModel(model);
    proxy->setFilterCaseSensitivity(Qt::CaseInsensitive);
    // Any column, so one box filters a table whose interesting column differs
    // from row to row -- a player in one, an ECO code in another.
    proxy->setFilterKeyColumn(-1);

    QTableView *view = new QTableView(parent);
    view->setModel(proxy);
    view->setSortingEnabled(true);
    view->setAlternatingRowColors(true);
    view->setSelectionBehavior(QAbstractItemView::SelectRows);
    view->setEditTriggers(QAbstractItemView::NoEditTriggers);
    view->verticalHeader()->setVisible(false);
    view->horizontalHeader()->setStretchLastSection(true);

    return {view, model, proxy};
}


void ChessReportWidget::BuildUi()
{
    m_games = MakeSection(this, QStringList()
        << tr("#") << tr("White") << tr("Black") << tr("Result")
        << tr("ECO") << tr("Event") << tr("Moves") << tr("Diagrams")
        << tr("File"));

    m_diagrams = MakeSection(this, QStringList()
        << tr("Position") << tr("Mode") << tr("Uses") << tr("Size")
        << tr("File"));

    m_notation = MakeSection(this, QStringList()
        << tr("Symbol") << tr("NAG") << tr("Count"));

    m_fonts = MakeSection(this, QStringList()
        << tr("Font") << tr("Used") << tr("Embedded") << tr("Size")
        << tr("File"));

    m_tabs = new QTabWidget(this);
    m_tabs->addTab(m_games.view,    tr("&Games"));
    m_tabs->addTab(m_diagrams.view, tr("&Diagrams"));
    m_tabs->addTab(m_notation.view, tr("&Notation"));
    m_tabs->addTab(m_fonts.view,    tr("&Fonts"));

    m_filter = new QLineEdit(this);
    m_filter->setPlaceholderText(tr("Filter"));
    m_filter->setClearButtonEnabled(true);

    QPushButton *save = new QPushButton(tr("Save Report..."), this);

    m_summary = new QLabel(this);
    m_summary->setWordWrap(true);

    QHBoxLayout *top = new QHBoxLayout();
    top->addWidget(m_filter, 1);
    top->addWidget(save);

    QVBoxLayout *layout = new QVBoxLayout(this);
    layout->addLayout(top);
    layout->addWidget(m_tabs, 1);
    layout->addWidget(m_summary);

    connect(m_filter, &QLineEdit::textChanged,
            this, &ChessReportWidget::FilterChanged);
    connect(save, &QPushButton::clicked, this, &ChessReportWidget::Save);

    for (QTableView *view : {m_games.view, m_diagrams.view,
                             m_notation.view, m_fonts.view}) {
        connect(view, &QTableView::doubleClicked,
                this, &ChessReportWidget::DoubleClicked);
    }
}


// --------------------------------------------------------------------------
// Building the report
// --------------------------------------------------------------------------

void ChessReportWidget::CreateReport(QSharedPointer<Book> book)
{
    for (Section *section : {&m_games, &m_diagrams, &m_notation, &m_fonts}) {
        section->model->removeRows(0, section->model->rowCount());
    }
    m_problem.clear();

    const QJsonObject report = AskForReport(book);
    if (!m_problem.isEmpty()) {
        m_summary->setText(m_problem);
        return;
    }

    FillGames(report);
    FillDiagrams(report);
    FillNotation(report);
    FillFonts(report);

    for (Section *section : {&m_games, &m_diagrams, &m_notation, &m_fonts}) {
        section->view->resizeColumnsToContents();
    }

    const QJsonArray languages = report.value("notation_languages").toArray();
    QStringList codes;
    for (const QJsonValue &value : languages) {
        codes << value.toString();
    }

    m_summary->setText(
        tr("%1 game(s), %2 distinct diagram(s) totalling %3. Notation: %4.")
            .arg(report.value("games").toArray().size())
            .arg(report.value("diagrams").toArray().size())
            .arg(HumanBytes(report.value("total_diagram_bytes").toInt()))
            .arg(codes.isEmpty()
                     //: The book's moves are not all in one language, which is
                     //: worth saying plainly rather than showing an empty cell.
                     ? tr("mixed languages")
                     : codes.join(QStringLiteral(", "))));
}


QJsonObject ChessReportWidget::AskForReport(QSharedPointer<Book> book)
{
    QJsonArray documents;
    QJsonArray stylesheets;
    QJsonArray files;

    FolderKeeper *folder = book->GetFolderKeeper();
    for (Resource *resource : folder->GetResourceList()) {
        QJsonObject entry;
        entry["bookpath"] = resource->GetRelativePath();
        // The size on disk, which is the only place it exists: a document that
        // references a diagram cannot say how big the file is.
        entry["bytes"] = QFileInfo(resource->GetFullPath()).size();
        files.append(entry);

        QJsonObject content;
        content["bookpath"] = resource->GetRelativePath();

        HTMLResource *html = qobject_cast<HTMLResource *>(resource);
        TextResource *text = qobject_cast<TextResource *>(resource);
        if (html) {
            content["text"] = html->GetText();
            documents.append(content);
        } else if (resource->Type() == Resource::CSSResourceType && text) {
            content["text"] = text->GetText();
            stylesheets.append(content);
        }
    }

    QJsonObject request;
    request["documents"] = documents;
    request["stylesheets"] = stylesheets;
    request["files"] = files;

    ChessRoutines routines;
    const QString reply = routines.BookReportInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        m_problem = ChessRoutines::ReplyError(reply);
        return QJsonObject();
    }
    return ChessRoutines::ReplyObject(reply);
}


// --------------------------------------------------------------------------
// Filling the tables
// --------------------------------------------------------------------------

//: A right-aligned number that sorts as a number. Setting the text alone would
//: sort 10 before 9, which in a book of 200 games is unusable.
static QStandardItem *NumberItem(qlonglong value, const QString &text = QString())
{
    QStandardItem *item = new QStandardItem();
    item->setData(value, Qt::DisplayRole);
    if (!text.isEmpty()) {
        item->setData(text, Qt::DisplayRole);
        item->setData(value, Qt::UserRole);
    }
    item->setTextAlignment(Qt::AlignRight | Qt::AlignVCenter);
    return item;
}


void ChessReportWidget::FillGames(const QJsonObject &report)
{
    for (const QJsonValue &value : report.value("games").toArray()) {
        const QJsonObject game = value.toObject();
        const QString bookpath = game.value("bookpath").toString();

        QList<QStandardItem *> row;
        row << NumberItem(game.value("number").toInt())
            << new QStandardItem(game.value("white").toString())
            << new QStandardItem(game.value("black").toString())
            << new QStandardItem(game.value("result").toString())
            << new QStandardItem(game.value("eco").toString())
            << new QStandardItem(game.value("event").toString())
            << NumberItem(game.value("moves").toInt())
            << NumberItem(game.value("diagrams").toInt())
            << new QStandardItem(bookpath);

        for (QStandardItem *item : row) {
            item->setData(bookpath, BookPathRole);
        }
        m_games.model->appendRow(row);
    }
}


void ChessReportWidget::FillDiagrams(const QJsonObject &report)
{
    for (const QJsonValue &value : report.value("diagrams").toArray()) {
        const QJsonObject diagram = value.toObject();
        const QJsonArray usedIn = diagram.value("used_in").toArray();
        const QString first = usedIn.isEmpty() ? QString()
                                               : usedIn.first().toString();

        QStandardItem *size = new QStandardItem();
        // Shown human-readable, sorted by the number: "4.1 KiB" sorts before
        // "900 B" as text, which would put the report in the wrong order in
        // the one place it exists to get right.
        size->setData(HumanBytes(diagram.value("bytes").toInt()), Qt::DisplayRole);
        size->setData(diagram.value("bytes").toInt(), Qt::UserRole);
        size->setTextAlignment(Qt::AlignRight | Qt::AlignVCenter);

        QList<QStandardItem *> row;
        row << new QStandardItem(diagram.value("fen").toString())
            << new QStandardItem(diagram.value("mode").toString())
            << NumberItem(diagram.value("uses").toInt())
            << size
            << new QStandardItem(diagram.value("href").toString());

        for (QStandardItem *item : row) {
            item->setData(first, BookPathRole);
        }
        m_diagrams.model->appendRow(row);
    }
    m_diagrams.proxy->setSortRole(Qt::UserRole);
}


void ChessReportWidget::FillNotation(const QJsonObject &report)
{
    for (const QJsonValue &value : report.value("notation").toArray()) {
        const QJsonObject entry = value.toObject();
        const QJsonValue nag = entry.value("nag");

        QList<QStandardItem *> row;
        row << new QStandardItem(entry.value("symbol").toString())
            << new QStandardItem(nag.isNull() ? QStringLiteral("—")
                                              : QString("$%1").arg(nag.toInt()))
            << NumberItem(entry.value("count").toInt());
        m_notation.model->appendRow(row);
    }
}


void ChessReportWidget::FillFonts(const QJsonObject &report)
{
    for (const QJsonValue &value : report.value("fonts").toArray()) {
        const QJsonObject font = value.toObject();

        QStandardItem *size = new QStandardItem(
            HumanBytes(font.value("bytes").toInt()));
        size->setTextAlignment(Qt::AlignRight | Qt::AlignVCenter);

        QList<QStandardItem *> row;
        row << new QStandardItem(font.value("family").toString())
            << new QStandardItem(font.value("used").toBool() ? tr("yes") : tr("no"))
            << new QStandardItem(font.value("embedded").toBool() ? tr("yes")
                                                                 : tr("no"))
            << size
            << new QStandardItem(font.value("href").toString());

        // A font the book asks for and does not carry renders as nothing in
        // every reader that has not got it. Marked, because that is the one
        // row in this table anybody has to act on.
        if (font.value("used").toBool() && !font.value("embedded").toBool()) {
            for (QStandardItem *item : row) {
                item->setForeground(QBrush(QColor(0xC0, 0x39, 0x2B)));
            }
        }
        m_fonts.model->appendRow(row);
    }
}


// --------------------------------------------------------------------------
// Interaction
// --------------------------------------------------------------------------

QTableView *ChessReportWidget::CurrentTable() const
{
    return qobject_cast<QTableView *>(m_tabs->currentWidget());
}


void ChessReportWidget::FilterChanged(const QString &text)
{
    // Every table, not only the visible one: switching tabs with a filter set
    // and finding it not applied there reads as the filter having been lost.
    for (const Section *section : {&m_games, &m_diagrams, &m_notation, &m_fonts}) {
        section->proxy->setFilterFixedString(text);
    }
}


void ChessReportWidget::DoubleClicked(const QModelIndex &index)
{
    if (!index.isValid()) {
        return;
    }
    const QString bookpath = index.data(BookPathRole).toString();
    if (!bookpath.isEmpty()) {
        emit OpenFileRequest(bookpath, 1, -1);
    }
}


void ChessReportWidget::Save()
{
    const QString path = QFileDialog::getSaveFileName(
        this, tr("Save Report"),
        m_lastDirSaved.isEmpty() ? QString() : m_lastDirSaved,
        tr("CSV files (*.csv)"));
    if (path.isEmpty()) {
        return;
    }
    m_lastDirSaved = QFileInfo(path).absolutePath();

    QTableView *view = CurrentTable();
    if (!view) {
        return;
    }
    QAbstractItemModel *model = view->model();

    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        return;
    }
    QTextStream out(&file);

    QStringList headers;
    for (int column = 0; column < model->columnCount(); ++column) {
        headers << model->headerData(column, Qt::Horizontal).toString();
    }
    out << headers.join(QLatin1Char(',')) << "\n";

    for (int row = 0; row < model->rowCount(); ++row) {
        QStringList cells;
        for (int column = 0; column < model->columnCount(); ++column) {
            QString cell = model->index(row, column).data().toString();
            // A FEN has no commas in it, but a player name and an event name
            // both do, and an unquoted one turns a row into two.
            cell.replace(QLatin1Char('"'), QStringLiteral("\"\""));
            cells << QLatin1Char('"') + cell + QLatin1Char('"');
        }
        out << cells.join(QLatin1Char(',')) << "\n";
    }
    file.close();
}
