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

    QJsonObject request;
    request["game"] = m_game;
    ChessRoutines routines;
    const QString reply = routines.MoveRows(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));

    // A row comes after the row it belongs under.
    QList<QTreeWidgetItem *> items;
    for (const QJsonValue &value : ChessRoutines::ReplyObject(reply).value("rows").toArray()) {
        const QJsonObject row = value.toObject();
        const int depth = row.value("depth").toInt();
        const QJsonValue parent = row.value("parent");

        QTreeWidgetItem *item = parent.isNull()
            ? new QTreeWidgetItem(this)
            : new QTreeWidgetItem(items.at(parent.toInt()));
        items.append(item);
        item->setText(0, row.value("label").toString());
        item->setData(0, PathRole, row.value("path").toArray().toVariantList());
        item->setData(0, FenRole, row.value("fen").toString());
        item->setData(0, DepthRole, depth);
        if (depth != 1) {
            // The main line stands out, and analysis of analysis recedes.
            QFont font = item->font(0);
            font.setBold(depth == 0);
            font.setItalic(depth > 1);
            item->setFont(0, font);
        }
        const QString comment = row.value("comment").toString();
        if (!comment.isEmpty()) {
            item->setToolTip(0, comment);
        }
    }

    expandAll();
    m_rebuilding = false;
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
    const QString reply = routines.EditGame(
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
