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
#ifndef IMAGEREGIONSELECTOR_H
#define IMAGEREGIONSELECTOR_H

#include <QImage>
#include <QRect>
#include <QWidget>

/**
 * An image with a rectangle drawn on it that the user can move and resize.
 *
 * The manual half of diagram recognition. Board detection is good but it is
 * not certain, and the cases it fails on -- two diagrams printed side by side,
 * a board with a caption inside its frame, a scan that caught the facing page
 * -- are all cases a person settles in two seconds by drawing a box round the
 * board. Without that, a failed detection is a dead end.
 *
 * The rectangle is reported in the coordinates of the image, not of the widget,
 * so the caller can hand it straight to the recogniser however the view is
 * scaled.
 */
class ImageRegionSelector : public QWidget
{
    Q_OBJECT

public:
    explicit ImageRegionSelector(QWidget *parent = nullptr);

    /** Show an image and reset the selection to the whole of it. */
    void setImage(const QImage &image);
    QImage image() const { return m_image; }

    /** The selection, in image pixels. Null when there is no image. */
    QRect region() const { return m_region; }

    /**
     * Move the selection, in image pixels.
     *
     * Used to show where the recogniser decided the board was, so that a
     * reviewer sees the same rectangle the reading was taken from and can
     * correct it rather than guess at it.
     */
    void setRegion(const QRect &region);

    /** Select the whole image again. */
    void selectAll();

    bool hasSelection() const;

    QSize sizeHint() const override;

signals:
    /** The user finished moving or resizing the rectangle. */
    void regionChanged(const QRect &region);

protected:
    void paintEvent(QPaintEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void resizeEvent(QResizeEvent *event) override;

private:
    /** Which part of the rectangle a press landed on. */
    enum class Grip {
        None, Inside,
        TopLeft, TopRight, BottomLeft, BottomRight,
        Left, Right, Top, Bottom
    };

    /** Where the image is drawn inside the widget, scaled and centred. */
    QRect viewport() const;

    QPoint toImage(const QPoint &widgetPoint) const;
    QRect toWidget(const QRect &imageRect) const;

    Grip gripAt(const QPoint &widgetPoint) const;
    void applyDrag(const QPoint &widgetPoint);
    Qt::CursorShape cursorFor(Grip grip) const;

    QImage m_image;
    QRect m_region;

    Grip m_grip = Grip::None;
    QPoint m_pressedAt;
    QRect m_regionAtPress;
};

#endif // IMAGEREGIONSELECTOR_H
