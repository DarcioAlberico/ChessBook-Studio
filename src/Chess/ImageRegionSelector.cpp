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

#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>

#include "Chess/ImageRegionSelector.h"

/** How near an edge a press has to be, in widget pixels, to grab it. */
static const int GRIP_SLACK = 7;

/** The rectangle may not be shrunk below this, in image pixels. */
static const int MINIMUM_SIDE = 24;


ImageRegionSelector::ImageRegionSelector(QWidget *parent)
    : QWidget(parent)
{
    setMouseTracking(true);
    setMinimumSize(220, 220);
    setFocusPolicy(Qt::StrongFocus);
}


void ImageRegionSelector::setImage(const QImage &image)
{
    m_image = image;
    m_region = image.isNull() ? QRect() : QRect(QPoint(0, 0), image.size());
    update();
}


void ImageRegionSelector::setRegion(const QRect &region)
{
    if (m_image.isNull()) {
        return;
    }
    const QRect bounds(QPoint(0, 0), m_image.size());
    const QRect wanted = region.intersected(bounds);
    if (wanted.width() < MINIMUM_SIDE || wanted.height() < MINIMUM_SIDE) {
        return;
    }
    m_region = wanted;
    update();
}


void ImageRegionSelector::selectAll()
{
    if (m_image.isNull()) {
        return;
    }
    m_region = QRect(QPoint(0, 0), m_image.size());
    update();
    emit regionChanged(m_region);
}


bool ImageRegionSelector::hasSelection() const
{
    return !m_image.isNull() && m_region.isValid();
}


QSize ImageRegionSelector::sizeHint() const
{
    return m_image.isNull() ? QSize(320, 320) : m_image.size().boundedTo(QSize(480, 480));
}


// --------------------------------------------------------------------------
// Geometry
// --------------------------------------------------------------------------

QRect ImageRegionSelector::viewport() const
{
    if (m_image.isNull()) {
        return QRect();
    }
    QSize scaled = m_image.size();
    scaled.scale(size(), Qt::KeepAspectRatio);
    const QPoint corner((width() - scaled.width()) / 2,
                        (height() - scaled.height()) / 2);
    return QRect(corner, scaled);
}


QPoint ImageRegionSelector::toImage(const QPoint &widgetPoint) const
{
    const QRect view = viewport();
    if (view.isEmpty()) {
        return QPoint();
    }
    const double x = double(widgetPoint.x() - view.left()) * m_image.width() / view.width();
    const double y = double(widgetPoint.y() - view.top()) * m_image.height() / view.height();
    return QPoint(qRound(x), qRound(y));
}


QRect ImageRegionSelector::toWidget(const QRect &imageRect) const
{
    const QRect view = viewport();
    if (view.isEmpty() || m_image.isNull()) {
        return QRect();
    }
    const double sx = double(view.width()) / m_image.width();
    const double sy = double(view.height()) / m_image.height();
    return QRect(view.left() + qRound(imageRect.left() * sx),
                 view.top() + qRound(imageRect.top() * sy),
                 qRound(imageRect.width() * sx),
                 qRound(imageRect.height() * sy));
}


ImageRegionSelector::Grip ImageRegionSelector::gripAt(const QPoint &point) const
{
    if (!hasSelection()) {
        return Grip::None;
    }
    const QRect box = toWidget(m_region);
    if (box.isEmpty()) {
        return Grip::None;
    }

    const bool nearLeft = qAbs(point.x() - box.left()) <= GRIP_SLACK;
    const bool nearRight = qAbs(point.x() - box.right()) <= GRIP_SLACK;
    const bool nearTop = qAbs(point.y() - box.top()) <= GRIP_SLACK;
    const bool nearBottom = qAbs(point.y() - box.bottom()) <= GRIP_SLACK;
    const bool withinX = point.x() >= box.left() - GRIP_SLACK
                      && point.x() <= box.right() + GRIP_SLACK;
    const bool withinY = point.y() >= box.top() - GRIP_SLACK
                      && point.y() <= box.bottom() + GRIP_SLACK;

    if (nearLeft && nearTop) return Grip::TopLeft;
    if (nearRight && nearTop) return Grip::TopRight;
    if (nearLeft && nearBottom) return Grip::BottomLeft;
    if (nearRight && nearBottom) return Grip::BottomRight;
    if (nearLeft && withinY) return Grip::Left;
    if (nearRight && withinY) return Grip::Right;
    if (nearTop && withinX) return Grip::Top;
    if (nearBottom && withinX) return Grip::Bottom;
    if (box.contains(point)) return Grip::Inside;
    return Grip::None;
}


Qt::CursorShape ImageRegionSelector::cursorFor(Grip grip) const
{
    switch (grip) {
    case Grip::TopLeft:
    case Grip::BottomRight:
        return Qt::SizeFDiagCursor;
    case Grip::TopRight:
    case Grip::BottomLeft:
        return Qt::SizeBDiagCursor;
    case Grip::Left:
    case Grip::Right:
        return Qt::SizeHorCursor;
    case Grip::Top:
    case Grip::Bottom:
        return Qt::SizeVerCursor;
    case Grip::Inside:
        return Qt::SizeAllCursor;
    default:
        return Qt::CrossCursor;
    }
}


// --------------------------------------------------------------------------
// Interaction
// --------------------------------------------------------------------------

void ImageRegionSelector::mousePressEvent(QMouseEvent *event)
{
    if (event->button() != Qt::LeftButton || m_image.isNull()) {
        QWidget::mousePressEvent(event);
        return;
    }

    m_pressedAt = event->pos();
    m_regionAtPress = m_region;
    m_grip = gripAt(event->pos());

    // A press on bare image starts a fresh rectangle. Dragging one out is
    // faster than nudging four edges of a wrong one into place.
    if (m_grip == Grip::None) {
        const QPoint start = toImage(event->pos());
        m_region = QRect(start, QSize(MINIMUM_SIDE, MINIMUM_SIDE));
        m_regionAtPress = m_region;
        m_grip = Grip::BottomRight;
    }
    setCursor(cursorFor(m_grip));
}


void ImageRegionSelector::mouseMoveEvent(QMouseEvent *event)
{
    if (m_grip == Grip::None) {
        setCursor(cursorFor(gripAt(event->pos())));
        QWidget::mouseMoveEvent(event);
        return;
    }
    applyDrag(event->pos());
}


void ImageRegionSelector::mouseReleaseEvent(QMouseEvent *event)
{
    if (m_grip == Grip::None) {
        QWidget::mouseReleaseEvent(event);
        return;
    }
    applyDrag(event->pos());
    m_grip = Grip::None;
    setCursor(Qt::CrossCursor);
    // Emitted on release rather than on every move: each change costs a
    // recognition pass, and re-reading the board sixty times a second while
    // the mouse is down would make the drag itself unusable.
    emit regionChanged(m_region);
}


void ImageRegionSelector::applyDrag(const QPoint &point)
{
    const QPoint now = toImage(point);
    const QPoint then = toImage(m_pressedAt);
    const QPoint moved = now - then;

    QRect wanted = m_regionAtPress;
    switch (m_grip) {
    case Grip::Inside:      wanted.translate(moved); break;
    case Grip::Left:        wanted.setLeft(m_regionAtPress.left() + moved.x()); break;
    case Grip::Right:       wanted.setRight(m_regionAtPress.right() + moved.x()); break;
    case Grip::Top:         wanted.setTop(m_regionAtPress.top() + moved.y()); break;
    case Grip::Bottom:      wanted.setBottom(m_regionAtPress.bottom() + moved.y()); break;
    case Grip::TopLeft:     wanted.setTopLeft(m_regionAtPress.topLeft() + moved); break;
    case Grip::TopRight:    wanted.setTopRight(m_regionAtPress.topRight() + moved); break;
    case Grip::BottomLeft:  wanted.setBottomLeft(m_regionAtPress.bottomLeft() + moved); break;
    case Grip::BottomRight: wanted.setBottomRight(m_regionAtPress.bottomRight() + moved); break;
    default: return;
    }

    wanted = wanted.normalized();
    if (wanted.width() < MINIMUM_SIDE) {
        wanted.setWidth(MINIMUM_SIDE);
    }
    if (wanted.height() < MINIMUM_SIDE) {
        wanted.setHeight(MINIMUM_SIDE);
    }

    // Kept inside the image by sliding rather than clipping, so dragging the
    // whole rectangle off the edge does not silently shrink it.
    const QRect bounds(QPoint(0, 0), m_image.size());
    if (wanted.width() > bounds.width()) {
        wanted.setWidth(bounds.width());
    }
    if (wanted.height() > bounds.height()) {
        wanted.setHeight(bounds.height());
    }
    if (wanted.left() < 0) wanted.moveLeft(0);
    if (wanted.top() < 0) wanted.moveTop(0);
    if (wanted.right() > bounds.right()) wanted.moveRight(bounds.right());
    if (wanted.bottom() > bounds.bottom()) wanted.moveBottom(bounds.bottom());

    m_region = wanted;
    update();
}


void ImageRegionSelector::resizeEvent(QResizeEvent *event)
{
    QWidget::resizeEvent(event);
    update();
}


// --------------------------------------------------------------------------
// Painting
// --------------------------------------------------------------------------

void ImageRegionSelector::paintEvent(QPaintEvent *event)
{
    Q_UNUSED(event)
    QPainter painter(this);
    painter.fillRect(rect(), palette().color(QPalette::Base));

    if (m_image.isNull()) {
        painter.setPen(palette().color(QPalette::PlaceholderText));
        painter.drawText(rect(), Qt::AlignCenter, tr("No image"));
        return;
    }

    const QRect view = viewport();
    painter.setRenderHint(QPainter::SmoothPixmapTransform, true);
    painter.drawImage(view, m_image);

    if (!hasSelection()) {
        return;
    }

    // Everything outside the rectangle is dimmed, which says "this part is
    // being ignored" far more directly than an outline does.
    const QRect box = toWidget(m_region);
    QPainterPath outside;
    outside.addRect(view);
    outside.addRect(box);
    painter.fillPath(outside, QColor(0, 0, 0, 0x66));

    painter.setPen(QPen(QColor(0xf0, 0xa8, 0x28), 2));
    painter.setBrush(Qt::NoBrush);
    painter.drawRect(box);

    painter.setBrush(QColor(0xf0, 0xa8, 0x28));
    painter.setPen(Qt::NoPen);
    const int knob = 4;
    for (const QPoint &corner : {box.topLeft(), box.topRight(),
                                 box.bottomLeft(), box.bottomRight()}) {
        painter.drawRect(QRect(corner - QPoint(knob, knob),
                               QSize(knob * 2, knob * 2)));
    }
}
