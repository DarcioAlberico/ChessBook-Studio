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

#include "EmbedPython/ChessRoutines.h"

#include <QContextMenuEvent>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QMenu>

#include "Chess/MoveListWidget.h"

static const char *START_FEN =
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

//: Roles on each tree item. The path is what every edit is addressed by.
static const int PathRole = Qt::UserRole + 1;
static const int FenRole = Qt::UserRole + 2;
static const int DepthRole = Qt::UserRole + 3;


static QVector<int> pathFromVariant(const QVariant &value)
{
    QVector<int> path;
    const QVariantList parts = value.toList();
    path.reserve(parts.size());
    for (const QVariant &part : parts) {
        path.append(part.toInt());
    }
    return path;
}


static QVariant pathToVariant(const QVector<int> &path)
{
    QVariantList parts;
    parts.reserve(path.size());
    for (int value : path) {
        parts.append(value);
    }
    return parts;
}


MoveListWidget::MoveListWidget(QWidget *parent)
    : QTreeWidget(parent),
      m_startFen(QString::fromLatin1(START_FEN))
{
    setColumnCount(1);
    setHeaderHidden(true);
    setUniformRowHeights(true);
    setSelectionMode(QAbstractItemView::SingleSelection);
    setEditTriggers(QAbstractItemView::NoEditTriggers);
    // The tree is a reading surface first; expanding by default means an
    // author sees the analysis they wrote rather than a row of arrows.
    setExpandsOnDoubleClick(false);

    connect(this, &QTreeWidget::itemSelectionChanged,
            this, &MoveListWidget::onSelectionChanged);
}


// --------------------------------------------------------------------------
// Building the tree
// --------------------------------------------------------------------------

void MoveListWidget::setGame(const QJsonObject &game)
{
    m_game = game;
    const QString fen = game.value("start_fen").toString();
    m_startFen = fen.isEmpty() ? QString::fromLatin1(START_FEN) : fen;
    rebuild();

    if (topLevelItemCount() > 0) {
        setCurrentItem(topLevelItem(0));
    } else {
        emit positionSelected(m_startFen);
    }
}


void MoveListWidget::rebuild()
{
    m_rebuilding = true;
    clear();
    appendLine(nullptr, m_game.value("moves").toArray(), QVector<int>(), 0);
    expandAll();
    m_rebuilding = false;
}


void MoveListWidget::appendLine(QTreeWidgetItem *parent, const QJsonArray &moves,
                                const QVector<int> &prefix, int depth)
{
    for (int index = 0; index < moves.size(); ++index) {
        const QJsonObject move = moves.at(index).toObject();

        QVector<int> path = prefix;
        path.append(index);

        // Black's move number is restated at the start of a line and after
        // anything that interrupted the flow, exactly as a book sets it.
        const bool forceNumber = (index == 0) || !move.value("comment_before")
                                                       .toString().isEmpty();

        QTreeWidgetItem *item = parent
            ? new QTreeWidgetItem(parent)
            : new QTreeWidgetItem(this);
        item->setText(0, labelFor(move, forceNumber));
        item->setData(0, PathRole, pathToVariant(path));
        item->setData(0, FenRole, move.value("fen_after").toString());
        item->setData(0, DepthRole, depth);

        if (depth == 0) {
            QFont font = item->font(0);
            font.setBold(true);
            item->setFont(0, font);
        } else if (depth > 1) {
            QFont font = item->font(0);
            font.setItalic(true);
            item->setFont(0, font);
        }

        const QString comment = move.value("comment_after").toString();
        if (!comment.isEmpty()) {
            item->setToolTip(0, comment);
        }

        const QJsonArray variations = move.value("variations").toArray();
        for (int line = 0; line < variations.size(); ++line) {
            QVector<int> branch = path;
            branch.append(line);
            appendLine(item, variations.at(line).toArray(), branch, depth + 1);
        }
    }
}


QString MoveListWidget::labelFor(const QJsonObject &move, bool forceNumber) const
{
    const int ply = move.value("ply").toInt(1);
    const int number = (ply + 1) / 2;
    const bool white = (ply % 2) == 1;

    QString text;
    if (white) {
        text = QString::number(number) + QLatin1String(".");
    } else if (forceNumber) {
        text = QString::number(number) + QString::fromUtf8("…");
    }
    if (!text.isEmpty()) {
        text += QLatin1Char(' ');
    }
    text += move.value("san").toString();

    // NAG symbols belong against the move with no space, the way Informator
    // sets them: "Nf3!?" is one token to the eye.
    const QJsonArray nags = move.value("nags").toArray();
    for (const QJsonValue &value : nags) {
        switch (value.toInt()) {
            case 1: text += QLatin1String("!"); break;
            case 2: text += QLatin1String("?"); break;
            case 3: text += QLatin1String("!!"); break;
            case 4: text += QLatin1String("??"); break;
            case 5: text += QLatin1String("!?"); break;
            case 6: text += QLatin1String("?!"); break;
            default: break;
        }
    }
    if (!move.value("comment_after").toString().isEmpty()) {
        text += QString::fromUtf8("  ▸");
    }
    return text;
}


// --------------------------------------------------------------------------
// Selection
// --------------------------------------------------------------------------

QVector<int> MoveListWidget::selectedPath() const
{
    const QTreeWidgetItem *item = currentItem();
    return item ? pathFromVariant(item->data(0, PathRole)) : QVector<int>();
}


QString MoveListWidget::selectedFen() const
{
    const QTreeWidgetItem *item = currentItem();
    if (!item) {
        return m_startFen;
    }
    const QString fen = item->data(0, FenRole).toString();
    return fen.isEmpty() ? m_startFen : fen;
}


void MoveListWidget::onSelectionChanged()
{
    if (m_rebuilding) {
        return;
    }
    emit positionSelected(selectedFen());
}


QTreeWidgetItem *MoveListWidget::itemForPath(const QVector<int> &path) const
{
    QList<QTreeWidgetItem *> items;
    for (int index = 0; index < topLevelItemCount(); ++index) {
        collectItems(topLevelItem(index), items);
    }
    for (QTreeWidgetItem *item : items) {
        if (pathFromVariant(item->data(0, PathRole)) == path) {
            return item;
        }
    }
    return nullptr;
}


void MoveListWidget::collectItems(QTreeWidgetItem *parent,
                                  QList<QTreeWidgetItem *> &into) const
{
    if (!parent) {
        return;
    }
    into.append(parent);
    for (int index = 0; index < parent->childCount(); ++index) {
        collectItems(parent->child(index), into);
    }
}


void MoveListWidget::selectPath(const QVector<int> &path)
{
    if (QTreeWidgetItem *item = itemForPath(path)) {
        setCurrentItem(item);
        scrollToItem(item);
    }
}


bool MoveListWidget::selectFen(const QString &fen)
{
    if (fen.isEmpty()) {
        return false;
    }
    QList<QTreeWidgetItem *> items;
    for (int index = 0; index < topLevelItemCount(); ++index) {
        collectItems(topLevelItem(index), items);
    }
    for (QTreeWidgetItem *item : items) {
        if (item->data(0, FenRole).toString() == fen) {
            setCurrentItem(item);
            scrollToItem(item);
            return true;
        }
    }
    return false;
}


// --------------------------------------------------------------------------
// Navigation
// --------------------------------------------------------------------------

void MoveListWidget::goToStart()
{
    if (topLevelItemCount() > 0) {
        setCurrentItem(topLevelItem(0));
    }
}


void MoveListWidget::goToEnd()
{
    // The last move of the main line, not the last item in the tree: the tree
    // ends inside whatever variation happens to be last, which is not where a
    // reader means by "the end of the game".
    if (topLevelItemCount() > 0) {
        setCurrentItem(topLevelItem(topLevelItemCount() - 1));
    }
}


void MoveListWidget::goToPrevious()
{
    QTreeWidgetItem *item = currentItem();
    if (!item) {
        goToStart();
        return;
    }
    if (QTreeWidgetItem *above = itemAbove(item)) {
        setCurrentItem(above);
    }
}


void MoveListWidget::goToNext()
{
    QTreeWidgetItem *item = currentItem();
    if (!item) {
        goToStart();
        return;
    }
    if (QTreeWidgetItem *below = itemBelow(item)) {
        setCurrentItem(below);
    }
}


void MoveListWidget::keyPressEvent(QKeyEvent *event)
{
    switch (event->key()) {
        case Qt::Key_Home:
            goToStart();
            return;
        case Qt::Key_End:
            goToEnd();
            return;
        default:
            break;
    }
    QTreeWidget::keyPressEvent(event);
}


// --------------------------------------------------------------------------
// Editing
// --------------------------------------------------------------------------

void MoveListWidget::contextMenuEvent(QContextMenuEvent *event)
{
    if (!currentItem()) {
        QTreeWidget::contextMenuEvent(event);
        return;
    }
    const int depth = currentItem()->data(0, DepthRole).toInt();

    QMenu menu(this);
    QAction *promote = menu.addAction(tr("Promote to main line"));
    promote->setEnabled(depth > 0);
    QAction *demote = menu.addAction(tr("Demote to variation"));
    menu.addSeparator();
    QAction *removeVariation = menu.addAction(tr("Delete this variation"));
    removeVariation->setEnabled(depth > 0);
    QAction *truncate = menu.addAction(tr("Delete from this move on"));

    QAction *chosen = menu.exec(event->globalPos());
    if (chosen == promote) {
        promoteSelection();
    } else if (chosen == demote) {
        demoteSelection();
    } else if (chosen == removeVariation) {
        deleteSelectedVariation();
    } else if (chosen == truncate) {
        truncateAtSelection();
    }
}


void MoveListWidget::promoteSelection()       { applyEdit(QStringLiteral("promote")); }
void MoveListWidget::demoteSelection()        { applyEdit(QStringLiteral("demote")); }
void MoveListWidget::deleteSelectedVariation(){ applyEdit(QStringLiteral("delete_variation")); }
void MoveListWidget::truncateAtSelection()    { applyEdit(QStringLiteral("delete_from")); }


void MoveListWidget::applyEdit(const QString &operation)
{
    const QVector<int> path = selectedPath();
    if (path.isEmpty()) {
        return;
    }

    QJsonArray pathArray;
    for (int value : path) {
        pathArray.append(value);
    }

    QJsonObject request;
    request["game"] = m_game;
    request["operation"] = operation;
    request["path"] = pathArray;

    ChessRoutines routines;
    const QString reply = routines.EditGameInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));

    if (!ChessRoutines::ReplyIsOk(reply)) {
        emit statusMessage(ChessRoutines::ReplyError(reply));
        return;
    }

    const QJsonObject result =
        ChessRoutines::ReplyObject(reply).value("result").toObject();
    if (!result.value("ok").toBool(false)) {
        // A refused edit is ordinary -- promoting the main line, deleting a
        // variation that is not one -- and says why.
        emit statusMessage(result.value("message").toString());
        return;
    }

    m_game = result.value("game").toObject();
    rebuild();

    // The edit renumbered the tree, so the caller cannot know where the
    // cursor belongs. The core says.
    QVector<int> landing;
    for (const QJsonValue &value : result.value("path").toArray()) {
        landing.append(value.toInt());
    }
    if (!landing.isEmpty()) {
        selectPath(landing);
    } else if (topLevelItemCount() > 0) {
        setCurrentItem(topLevelItem(0));
    }

    emit gameEdited(m_game);
    emit positionSelected(selectedFen());
}
