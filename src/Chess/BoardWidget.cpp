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

#include <QApplication>
#include <QClipboard>
#include <QContextMenuEvent>
#include <QFocusEvent>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeyEvent>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QResizeEvent>
#include <QSvgRenderer>
#include <QtMath>

#include "Chess/BoardWidget.h"

static const char *START_FEN =
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

//: The board never draws smaller than this; below it a piece is a smudge.
static const int MIN_SQUARE = 16;
static const int DEFAULT_SQUARE = 48;

//: Room for the coordinate labels along two edges, as a fraction of a square.
static const double COORDINATE_MARGIN = 0.45;


/**
 * The piece drawings, fetched once from the Python core.
 *
 * They come from the same vector set the book is typeset with, so what an
 * author picks on screen is what the reader gets. Loading is lazy and cached
 * for the lifetime of the process: it is one bridge call, and doing it per
 * repaint would put the interpreter lock on the paint path.
 */
class PieceArtwork
{
public:
    static PieceArtwork &instance()
    {
        static PieceArtwork artwork;
        return artwork;
    }

    /** The renderer for a piece symbol, or nullptr if the set failed to load. */
    QSvgRenderer *rendererFor(const QString &symbol)
    {
        ensureLoaded();
        return m_renderers.value(symbol, nullptr);
    }

    bool isAvailable()
    {
        ensureLoaded();
        return !m_renderers.isEmpty();
    }

private:
    PieceArtwork() = default;

    ~PieceArtwork()
    {
        qDeleteAll(m_renderers);
    }

    void ensureLoaded()
    {
        if (m_attempted) {
            return;
        }
        m_attempted = true;

        ChessRoutines routines;
        const QString reply = routines.PieceSetInPython(QString("{}"));
        if (!ChessRoutines::ReplyIsOk(reply)) {
            return;
        }
        const QJsonObject pieces =
            ChessRoutines::ReplyObject(reply).value("pieces").toObject();
        for (auto it = pieces.constBegin(); it != pieces.constEnd(); ++it) {
            const QByteArray markup = it.value().toString().toUtf8();
            QSvgRenderer *renderer = new QSvgRenderer(markup);
            if (renderer->isValid()) {
                m_renderers.insert(it.key(), renderer);
            } else {
                delete renderer;
            }
        }
    }

    bool m_attempted = false;
    QHash<QString, QSvgRenderer *> m_renderers;
};


BoardWidget::BoardWidget(QWidget *parent)
    : QWidget(parent),
      m_fen(QString::fromLatin1(START_FEN))
{
    setMinimumSize(minimumSizeHint());
    setMouseTracking(true);
    setFocusPolicy(Qt::StrongFocus);

    // Without a name a screen reader announces "panel"; with it, the widget
    // says what it is and how to work it, which is the whole of the discovery
    // problem for a control that is one big custom-painted rectangle.
    setAccessibleName(tr("Chess board"));
    setAccessibleDescription(
        tr("Arrow keys move between squares, Space picks a piece up and puts "
           "it down, Escape cancels."));

    applyPalette();
    reloadPosition();
}


// --------------------------------------------------------------------------
// Position
// --------------------------------------------------------------------------

bool BoardWidget::setFen(const QString &fen)
{
    const QString wanted = fen.trimmed();
    if (wanted.isEmpty() || wanted == m_fen) {
        return !wanted.isEmpty();
    }

    const QString previous = m_fen;
    m_fen = wanted;
    reloadPosition();

    if (m_pieces.isEmpty() && wanted.contains(QChar('/'))) {
        // The core could not read it. Put back what the user was looking at
        // rather than clearing the board: a typo in a data-fen attribute must
        // not silently wipe the position on screen.
        m_fen = previous;
        reloadPosition();
        emit statusMessage(tr("That position could not be read."));
        return false;
    }

    m_dragging = false;
    m_dragFrom.clear();
    m_destinations.clear();
    update();
    emit positionChanged(m_fen);
    return true;
}


void BoardWidget::reloadPosition()
{
    m_pieces.clear();
    m_check = false;
    m_kingSquare.clear();

    QJsonObject request;
    request["fen"] = m_fen;
    request["legal_moves"] = false;   // fetched per drag, not per position

    ChessRoutines routines;
    const QString reply = routines.PositionInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        return;
    }

    const QJsonObject payload = ChessRoutines::ReplyObject(reply);
    const QJsonObject pieces = payload.value("pieces").toObject();
    for (auto it = pieces.constBegin(); it != pieces.constEnd(); ++it) {
        m_pieces.insert(it.key(), it.value().toString());
    }
    m_sideToMove = payload.value("turn").toString(QStringLiteral("w"));
    m_check = payload.value("check").toBool(false);
    m_kingSquare = payload.value("king_square").toString();

    // The core normalises; keeping its spelling means a round trip through the
    // widget does not churn the FEN a book records.
    const QString normalised = payload.value("fen").toString();
    if (!normalised.isEmpty()) {
        m_fen = normalised;
    }
}


void BoardWidget::setMode(Mode mode)
{
    if (m_mode == mode) {
        return;
    }
    m_mode = mode;
    m_dragging = false;
    m_dragFrom.clear();
    m_destinations.clear();
    update();
}


void BoardWidget::setHighlights(const QStringList &squares)
{
    m_highlights = squares;
    update();
}


void BoardWidget::setUncertainSquares(const QStringList &squares)
{
    m_uncertain = squares;
    update();
}


void BoardWidget::setArrows(const QStringList &arrows)
{
    m_arrows = arrows;
    update();
}


void BoardWidget::setCoordinatesVisible(bool visible)
{
    if (m_coordinates == visible) {
        return;
    }
    m_coordinates = visible;
    update();
}


void BoardWidget::flip()
{
    setFlipped(!m_flipped);
}


void BoardWidget::setFlipped(bool flipped)
{
    if (m_flipped == flipped) {
        return;
    }
    m_flipped = flipped;
    update();
}


void BoardWidget::clearBoard()
{
    m_pieces.clear();
    commitSetupEdit();
}


void BoardWidget::resetToStartPosition()
{
    setFen(QString::fromLatin1(START_FEN));
}


void BoardWidget::copyFen()
{
    QApplication::clipboard()->setText(m_fen);
    emit statusMessage(tr("Position copied as FEN."));
}


bool BoardWidget::pasteFen()
{
    const QString text = QApplication::clipboard()->text().trimmed();
    if (text.isEmpty()) {
        emit statusMessage(tr("The clipboard is empty."));
        return false;
    }
    return setFen(text);
}


// --------------------------------------------------------------------------
// Geometry
// --------------------------------------------------------------------------

int BoardWidget::squareSize() const
{
    const double margin = m_coordinates ? COORDINATE_MARGIN : 0.0;
    // The board plus its labels must fit in the shorter side.
    const double available = qMin(width(), height());
    const int size = static_cast<int>(available / (8.0 + margin));
    return qMax(MIN_SQUARE, size);
}


QPoint BoardWidget::boardOrigin() const
{
    const int size = squareSize();
    const double margin = m_coordinates ? COORDINATE_MARGIN * size : 0.0;
    const int board = size * 8;
    const int totalWidth = board + static_cast<int>(margin);
    const int totalHeight = board + static_cast<int>(margin);
    // Labels sit on the left and below, so the board itself is offset right.
    return QPoint((width() - totalWidth) / 2 + static_cast<int>(margin),
                  (height() - totalHeight) / 2);
}


bool BoardWidget::squareToGrid(const QString &square, int *column, int *row) const
{
    if (square.size() < 2) {
        return false;
    }
    const int file = square.at(0).toLatin1() - 'a';
    const int rank = square.at(1).toLatin1() - '1';
    if (file < 0 || file > 7 || rank < 0 || rank > 7) {
        return false;
    }
    *column = m_flipped ? 7 - file : file;
    *row = m_flipped ? rank : 7 - rank;
    return true;
}


QPoint BoardWidget::squareTopLeft(const QString &square) const
{
    int column = 0;
    int row = 0;
    if (!squareToGrid(square, &column, &row)) {
        return QPoint();
    }
    const int size = squareSize();
    const QPoint origin = boardOrigin();
    return QPoint(origin.x() + column * size, origin.y() + row * size);
}


QString BoardWidget::squareAt(const QPoint &point) const
{
    const int size = squareSize();
    const QPoint origin = boardOrigin();
    const int column = (point.x() - origin.x()) / size;
    const int row = (point.y() - origin.y()) / size;

    // Integer division rounds towards zero, so a point left of or above the
    // board would land on column 0 rather than outside it.
    if (point.x() < origin.x() || point.y() < origin.y()) {
        return QString();
    }
    if (column < 0 || column > 7 || row < 0 || row > 7) {
        return QString();
    }

    const int file = m_flipped ? 7 - column : column;
    const int rank = m_flipped ? row : 7 - row;
    return QString(QChar('a' + file)) + QString(QChar('1' + rank));
}


QSize BoardWidget::sizeHint() const
{
    const int side = DEFAULT_SQUARE * 8 +
                     static_cast<int>(DEFAULT_SQUARE * COORDINATE_MARGIN);
    return QSize(side, side);
}


QSize BoardWidget::minimumSizeHint() const
{
    const int side = MIN_SQUARE * 8 +
                     static_cast<int>(MIN_SQUARE * COORDINATE_MARGIN);
    return QSize(side, side);
}


void BoardWidget::resizeEvent(QResizeEvent *event)
{
    QWidget::resizeEvent(event);
    update();
}


// --------------------------------------------------------------------------
// Painting
// --------------------------------------------------------------------------

void BoardWidget::applyPalette()
{
    // Derived from the widget palette rather than fixed, so the board does not
    // glare white inside Sigil's dark theme.
    const QColor base = palette().color(QPalette::Base);
    const bool dark = base.lightness() < 128;

    m_lightSquare = dark ? QColor(0x6d, 0x6b, 0x66) : QColor(0xf0, 0xd9, 0xb5);
    m_darkSquare = dark ? QColor(0x3f, 0x3e, 0x3b) : QColor(0xb5, 0x88, 0x63);
    m_highlightColour = QColor(0xba, 0xca, 0x2b, 0x99);
    // Amber, and not merely a second highlight: it has to read as a warning
    // in both themes, and it has to survive being drawn under a piece.
    m_uncertainColour = dark ? QColor(0xd0, 0x8a, 0x1e, 0xb0)
                             : QColor(0xf0, 0xa8, 0x28, 0xb0);
    m_destinationColour = QColor(0x20, 0x90, 0x20, 0x77);
    m_checkColour = QColor(0xd0, 0x30, 0x30, 0x99);
}


void BoardWidget::paintEvent(QPaintEvent *event)
{
    Q_UNUSED(event)
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing, true);

    paintSquares(painter);
    paintCheckIndicator(painter);
    paintCoordinates(painter);
    paintPieces(painter);
    paintArrows(painter);
    paintKeyboardCursor(painter);
    paintDragged(painter);
}


void BoardWidget::paintKeyboardCursor(QPainter &painter)
{
    if (m_cursor.isEmpty()) {
        return;   // nobody has used the keyboard here
    }

    const int size = squareSize();

    // Two rings in contrasting colours rather than one. A single ring is
    // invisible against whichever square colour it happens to resemble, and
    // the board has two -- so the light ring shows on the dark squares and the
    // dark ring on the light ones, wherever the cursor lands.
    const auto ring = [&](const QString &square, int inset, Qt::PenStyle style) {
        const QPoint topLeft = squareTopLeft(square);
        const QRect outer(topLeft, QSize(size, size));

        painter.setBrush(Qt::NoBrush);
        painter.setPen(QPen(QColor(255, 255, 255, 220), 2, style));
        painter.drawRect(outer.adjusted(inset + 1, inset + 1, -inset - 1, -inset - 1));
        painter.setPen(QPen(QColor(0, 0, 0, 220), 2, style));
        painter.drawRect(outer.adjusted(inset + 3, inset + 3, -inset - 3, -inset - 3));
    };

    // The square picked up is drawn dashed, so "where I am" and "what I am
    // carrying" are two different marks and not one you have to remember.
    if (!m_keyHeld.isEmpty() && m_keyHeld != m_cursor) {
        ring(m_keyHeld, 0, Qt::DashLine);
    }
    ring(m_cursor, 0, m_keyHeld == m_cursor ? Qt::DashLine : Qt::SolidLine);
}


// --------------------------------------------------------------------------
// Keyboard
//
// The board took focus from its first day and did nothing with it, so a
// keyboard user could tab onto it and be stuck there. Phase 7.
// --------------------------------------------------------------------------

void BoardWidget::focusInEvent(QFocusEvent *event)
{
    QWidget::focusInEvent(event);
    if (event->reason() == Qt::MouseFocusReason) {
        return;   // a click already said where the user is looking
    }
    if (m_cursor.isEmpty()) {
        // Somewhere with something on it, so the first announcement is
        // informative: the side to move's king, or e4 on an empty board.
        m_cursor = m_kingSquare.isEmpty() ? QStringLiteral("e4") : m_kingSquare;
    }
    announceCursor();
    update();
}


void BoardWidget::keyPressEvent(QKeyEvent *event)
{
    if (m_cursor.isEmpty()) {
        m_cursor = m_kingSquare.isEmpty() ? QStringLiteral("e4") : m_kingSquare;
    }

    switch (event->key()) {
        case Qt::Key_Left:   moveCursor(-1, 0); return;
        case Qt::Key_Right:  moveCursor(1, 0);  return;
        case Qt::Key_Up:     moveCursor(0, 1);  return;
        case Qt::Key_Down:   moveCursor(0, -1); return;
        case Qt::Key_Home:   m_cursor = QStringLiteral("a1"); announceCursor();
                             update(); return;
        case Qt::Key_End:    m_cursor = QStringLiteral("h8"); announceCursor();
                             update(); return;
        case Qt::Key_Space:
        case Qt::Key_Return:
        case Qt::Key_Enter:
            activateCursor();
            return;
        case Qt::Key_Escape:
            if (!m_keyHeld.isEmpty()) {
                m_keyHeld.clear();
                m_destinations.clear();
                emit statusMessage(tr("Cancelled."));
                update();
                return;
            }
            break;
        default:
            break;
    }
    QWidget::keyPressEvent(event);
}


void BoardWidget::moveCursor(int files, int ranks)
{
    int file = m_cursor.at(0).unicode() - 'a';
    int rank = m_cursor.at(1).unicode() - '1';

    // Arrows follow the *screen*, not the board: with Black at the bottom,
    // pressing Right has to move right. A keyboard user watching the board
    // flip and the arrows keep their old meaning would have to think in two
    // coordinate systems at once.
    file = qBound(0, file + (m_flipped ? -files : files), 7);
    rank = qBound(0, rank + (m_flipped ? -ranks : ranks), 7);

    const QString wanted =
        QString(QChar('a' + file)) + QString(QChar('1' + rank));
    if (wanted == m_cursor) {
        return;   // at the edge; no announcement, no repaint
    }
    m_cursor = wanted;
    announceCursor();
    update();
}


void BoardWidget::activateCursor()
{
    if (m_mode == Mode::View) {
        emit squareClicked(m_cursor);
        return;
    }

    if (m_keyHeld.isEmpty()) {
        if (!m_pieces.contains(m_cursor)) {
            emit statusMessage(tr("%1 is empty.").arg(m_cursor));
            return;
        }
        m_keyHeld = m_cursor;
        if (m_mode == Mode::Play) {
            loadDestinations(m_cursor);
        }
        emit statusMessage(
            tr("Picked up %1. Move with the arrows, put down with Space, "
               "cancel with Escape.").arg(describeSquare(m_cursor)));
        update();
        return;
    }

    const QString from = m_keyHeld;
    m_keyHeld.clear();

    if (from == m_cursor) {
        m_destinations.clear();
        emit statusMessage(tr("Put back on %1.").arg(from));
        update();
        return;
    }

    // The same two paths a drag takes, so a move made by keyboard and a move
    // made by mouse are the same move -- including the promotion chooser and
    // the legality check, which live on the other side of the bridge.
    if (m_mode == Mode::Setup) {
        m_pieces.insert(m_cursor, m_pieces.value(from));
        m_pieces.remove(from);
        m_destinations.clear();
        commitSetupEdit();
        return;
    }
    m_destinations.clear();
    attemptMove(from, m_cursor);
}


QString BoardWidget::describeSquare(const QString &square) const
{
    const QString symbol = m_pieces.value(square);
    if (symbol.isEmpty()) {
        return tr("%1, empty").arg(square);
    }

    // Named, not lettered. "K" read aloud is the letter K, and a reader who
    // has to remember that N is a knight is doing the widget's work.
    const bool white = symbol.at(0).isUpper();
    QString piece;
    switch (symbol.at(0).toLower().unicode()) {
        case 'k': piece = tr("king");   break;
        case 'q': piece = tr("queen");  break;
        case 'r': piece = tr("rook");   break;
        case 'b': piece = tr("bishop"); break;
        case 'n': piece = tr("knight"); break;
        case 'p': piece = tr("pawn");   break;
        default:  piece = symbol;       break;
    }
    return white ? tr("%1, white %2").arg(square, piece)
                 : tr("%1, black %2").arg(square, piece);
}


void BoardWidget::announceCursor()
{
    const QString description = describeSquare(m_cursor);

    // Both: the accessible description is what a screen reader reads when it
    // examines the widget, and the status line is what it reads when the
    // cursor moves. Neither on its own covers both moments.
    setAccessibleDescription(description);
    emit squareAnnounced(description);
}


void BoardWidget::paintSquares(QPainter &painter)
{
    const int size = squareSize();
    const QPoint origin = boardOrigin();

    for (int row = 0; row < 8; ++row) {
        for (int column = 0; column < 8; ++column) {
            const QRect rect(origin.x() + column * size,
                             origin.y() + row * size, size, size);
            // a1 is dark. With the board unflipped, row 7 column 0 is a1.
            const bool light = ((row + column) % 2) == 0;
            painter.fillRect(rect, light ? m_lightSquare : m_darkSquare);
        }
    }

    for (const QString &square : m_highlights) {
        const QPoint corner = squareTopLeft(square);
        if (!corner.isNull()) {
            painter.fillRect(QRect(corner, QSize(size, size)), m_highlightColour);
        }
    }

    // Uncertain squares get a filled corner wedge and a border rather than a
    // wash over the whole square: the wash would sit under the very piece the
    // reviewer is being asked to check, and dim the thing they are looking at.
    if (!m_uncertain.isEmpty()) {
        painter.save();
        painter.setPen(QPen(m_uncertainColour, qMax(2, size / 16)));
        painter.setBrush(Qt::NoBrush);
        const int inset = qMax(1, size / 16);
        for (const QString &square : m_uncertain) {
            const QPoint corner = squareTopLeft(square);
            if (corner.isNull()) {
                continue;
            }
            painter.drawRect(QRect(corner, QSize(size, size))
                                 .adjusted(inset, inset, -inset, -inset));
            const int wedge = qMax(4, size / 4);
            QPolygon flag;
            flag << corner
                 << corner + QPoint(wedge, 0)
                 << corner + QPoint(0, wedge);
            painter.setPen(Qt::NoPen);
            painter.setBrush(m_uncertainColour);
            painter.drawPolygon(flag);
            painter.setPen(QPen(m_uncertainColour, qMax(2, size / 16)));
            painter.setBrush(Qt::NoBrush);
        }
        painter.restore();
    }

    // Destination dots: a filled circle on an empty square, a ring on an
    // occupied one, which is the convention every online board uses and which
    // tells a player at a glance whether a move is a capture.
    painter.save();
    painter.setPen(Qt::NoPen);
    painter.setBrush(m_destinationColour);
    for (const QString &square : m_destinations) {
        const QPoint corner = squareTopLeft(square);
        if (corner.isNull()) {
            continue;
        }
        const QRect rect(corner, QSize(size, size));
        if (m_pieces.contains(square)) {
            painter.setBrush(Qt::NoBrush);
            QPen pen(m_destinationColour);
            pen.setWidth(qMax(2, size / 12));
            painter.setPen(pen);
            painter.drawEllipse(rect.adjusted(size / 12, size / 12,
                                              -size / 12, -size / 12));
            painter.setPen(Qt::NoPen);
            painter.setBrush(m_destinationColour);
        } else {
            const int inset = size / 3;
            painter.drawEllipse(rect.adjusted(inset, inset, -inset, -inset));
        }
    }
    painter.restore();
}


void BoardWidget::paintCheckIndicator(QPainter &painter)
{
    if (!m_check || m_kingSquare.isEmpty()) {
        return;
    }
    const QPoint corner = squareTopLeft(m_kingSquare);
    if (corner.isNull()) {
        return;
    }
    const int size = squareSize();
    QRadialGradient gradient(QPointF(corner) + QPointF(size / 2.0, size / 2.0),
                             size / 1.6);
    gradient.setColorAt(0.0, m_checkColour);
    gradient.setColorAt(1.0, QColor(m_checkColour.red(), m_checkColour.green(),
                                    m_checkColour.blue(), 0));
    painter.fillRect(QRect(corner, QSize(size, size)), gradient);
}


void BoardWidget::paintCoordinates(QPainter &painter)
{
    if (!m_coordinates) {
        return;
    }
    const int size = squareSize();
    const QPoint origin = boardOrigin();
    const int margin = static_cast<int>(size * COORDINATE_MARGIN);

    QFont font = painter.font();
    font.setPixelSize(qMax(8, static_cast<int>(size * 0.28)));
    painter.setFont(font);
    painter.setPen(palette().color(QPalette::WindowText));

    for (int index = 0; index < 8; ++index) {
        const int file = m_flipped ? 7 - index : index;
        const int rank = m_flipped ? index : 7 - index;

        painter.drawText(QRect(origin.x() + index * size,
                               origin.y() + 8 * size, size, margin),
                         Qt::AlignCenter, QString(QChar('a' + file)));
        painter.drawText(QRect(origin.x() - margin, origin.y() + index * size,
                               margin, size),
                         Qt::AlignCenter, QString::number(rank + 1));
    }
}


void BoardWidget::paintPiece(QPainter &painter, const QRect &rect,
                             const QString &symbol)
{
    QSvgRenderer *renderer = PieceArtwork::instance().rendererFor(symbol);
    if (renderer) {
        renderer->render(&painter, QRectF(rect));
        return;
    }

    // The core is unreachable, so the artwork never arrived. Unicode chess
    // pieces are in every system font worth the name and keep the board
    // usable instead of blank.
    static const QHash<QString, QString> fallback = {
        {"K", QString::fromUtf8("♔")}, {"Q", QString::fromUtf8("♕")},
        {"R", QString::fromUtf8("♖")}, {"B", QString::fromUtf8("♗")},
        {"N", QString::fromUtf8("♘")}, {"P", QString::fromUtf8("♙")},
        {"k", QString::fromUtf8("♚")}, {"q", QString::fromUtf8("♛")},
        {"r", QString::fromUtf8("♜")}, {"b", QString::fromUtf8("♝")},
        {"n", QString::fromUtf8("♞")}, {"p", QString::fromUtf8("♟")},
    };
    painter.save();
    QFont font = painter.font();
    font.setPixelSize(static_cast<int>(rect.height() * 0.82));
    painter.setFont(font);
    painter.setPen(palette().color(QPalette::WindowText));
    painter.drawText(rect, Qt::AlignCenter, fallback.value(symbol));
    painter.restore();
}


void BoardWidget::paintPieces(QPainter &painter)
{
    const int size = squareSize();
    for (auto it = m_pieces.constBegin(); it != m_pieces.constEnd(); ++it) {
        if (m_dragging && it.key() == m_dragFrom) {
            continue;   // it is under the cursor instead
        }
        const QPoint corner = squareTopLeft(it.key());
        if (!corner.isNull()) {
            paintPiece(painter, QRect(corner, QSize(size, size)), it.value());
        }
    }
}


void BoardWidget::paintDragged(QPainter &painter)
{
    if (!m_dragging || m_dragPiece.isEmpty()) {
        return;
    }
    const int size = squareSize();
    const QRect rect(m_dragPos.x() - size / 2, m_dragPos.y() - size / 2,
                     size, size);
    paintPiece(painter, rect, m_dragPiece);
}


void BoardWidget::paintArrows(QPainter &painter)
{
    if (m_arrows.isEmpty()) {
        return;
    }
    const int size = squareSize();
    painter.save();
    painter.setRenderHint(QPainter::Antialiasing, true);

    for (const QString &entry : m_arrows) {
        const QStringList parts = entry.split(QChar(':'));
        const QString move = parts.value(0);
        if (move.size() < 4) {
            continue;
        }
        QColor colour = parts.size() > 1 ? QColor(parts.at(1))
                                         : QColor(0x15, 0x78, 0x1d, 0xb0);
        if (!colour.isValid()) {
            colour = QColor(0x15, 0x78, 0x1d, 0xb0);
        }

        const QPoint from = squareTopLeft(move.left(2));
        const QPoint to = squareTopLeft(move.mid(2, 2));
        if (from.isNull() || to.isNull()) {
            continue;
        }
        const QPointF start = QPointF(from) + QPointF(size / 2.0, size / 2.0);
        const QPointF end = QPointF(to) + QPointF(size / 2.0, size / 2.0);

        QPen pen(colour);
        pen.setWidth(qMax(3, size / 8));
        pen.setCapStyle(Qt::RoundCap);
        painter.setPen(pen);

        // Stop the shaft short so the head does not sit on top of it.
        const QLineF shaft(start, end);
        const double head = qMax(6.0, size * 0.28);
        if (shaft.length() <= head) {
            continue;
        }
        const QPointF tip = shaft.pointAt(1.0 - head / shaft.length());
        painter.drawLine(start, tip);

        const double angle = qAtan2(end.y() - start.y(), end.x() - start.x());
        QPainterPath arrow;
        arrow.moveTo(end);
        arrow.lineTo(end.x() - head * qCos(angle - M_PI / 7.0),
                     end.y() - head * qSin(angle - M_PI / 7.0));
        arrow.lineTo(end.x() - head * qCos(angle + M_PI / 7.0),
                     end.y() - head * qSin(angle + M_PI / 7.0));
        arrow.closeSubpath();
        painter.fillPath(arrow, colour);
    }
    painter.restore();
}


// --------------------------------------------------------------------------
// Mouse
// --------------------------------------------------------------------------

void BoardWidget::mousePressEvent(QMouseEvent *event)
{
    const QString square = squareAt(event->pos());
    if (square.isEmpty()) {
        QWidget::mousePressEvent(event);
        return;
    }
    emit squareClicked(square);

    // The keyboard picks up where the mouse left off. Two cursors that ignore
    // each other is how a user clicks a square, presses Right, and ends up
    // somewhere else entirely.
    if (m_cursor != square) {
        m_cursor = square;
        setAccessibleDescription(describeSquare(square));
    }
    m_keyHeld.clear();

    if (event->button() != Qt::LeftButton || m_mode == Mode::View) {
        QWidget::mousePressEvent(event);
        return;
    }
    if (!m_pieces.contains(square)) {
        return;
    }

    m_dragFrom = square;
    m_dragPiece = m_pieces.value(square);
    m_dragPos = event->pos();
    m_dragging = true;

    if (m_mode == Mode::Play) {
        loadDestinations(square);
    }
    update();
}


void BoardWidget::mouseMoveEvent(QMouseEvent *event)
{
    if (!m_dragging) {
        QWidget::mouseMoveEvent(event);
        return;
    }
    m_dragPos = event->pos();
    update();
}


void BoardWidget::mouseReleaseEvent(QMouseEvent *event)
{
    if (!m_dragging) {
        QWidget::mouseReleaseEvent(event);
        return;
    }

    const QString from = m_dragFrom;
    const QString to = squareAt(event->pos());

    m_dragging = false;
    m_dragFrom.clear();
    m_dragPiece.clear();
    m_destinations.clear();

    if (to.isEmpty()) {
        // Dragged off the board. In setup mode that removes the piece, which
        // is what every position editor does; in play mode it is a cancel.
        if (m_mode == Mode::Setup) {
            m_pieces.remove(from);
            commitSetupEdit();
            return;
        }
        update();
        return;
    }

    if (to == from) {
        update();
        return;
    }

    if (m_mode == Mode::Setup) {
        m_pieces.insert(to, m_pieces.value(from));
        m_pieces.remove(from);
        commitSetupEdit();
        return;
    }

    attemptMove(from, to);
}


void BoardWidget::contextMenuEvent(QContextMenuEvent *event)
{
    if (m_mode != Mode::Setup) {
        QWidget::contextMenuEvent(event);
        return;
    }
    const QString square = squareAt(event->pos());
    if (square.isEmpty()) {
        QWidget::contextMenuEvent(event);
        return;
    }
    showSetupMenuFor(square, event->globalPos());
}


void BoardWidget::showSetupMenuFor(const QString &square, const QPoint &globalPos)
{
    QMenu menu(this);
    const QString existing = m_pieces.value(square);

    static const char *symbols = "KQRBNPkqrbnp";
    static const char *names[] = {
        QT_TR_NOOP("White king"),   QT_TR_NOOP("White queen"),
        QT_TR_NOOP("White rook"),   QT_TR_NOOP("White bishop"),
        QT_TR_NOOP("White knight"), QT_TR_NOOP("White pawn"),
        QT_TR_NOOP("Black king"),   QT_TR_NOOP("Black queen"),
        QT_TR_NOOP("Black rook"),   QT_TR_NOOP("Black bishop"),
        QT_TR_NOOP("Black knight"), QT_TR_NOOP("Black pawn"),
    };

    for (int index = 0; index < 12; ++index) {
        const QString symbol = QString(QChar(symbols[index]));
        QAction *action = menu.addAction(tr(names[index]));
        action->setCheckable(true);
        action->setChecked(existing == symbol);
        action->setData(symbol);
    }
    menu.addSeparator();
    QAction *empty = menu.addAction(tr("Empty"));
    empty->setData(QString());

    QAction *chosen = menu.exec(globalPos);
    if (!chosen) {
        return;
    }
    const QString symbol = chosen->data().toString();
    if (symbol.isEmpty()) {
        m_pieces.remove(square);
    } else {
        m_pieces.insert(square, symbol);
    }
    commitSetupEdit();
}


// --------------------------------------------------------------------------
// Chess, all of it delegated
// --------------------------------------------------------------------------

void BoardWidget::loadDestinations(const QString &square)
{
    m_destinations.clear();

    QJsonObject request;
    request["fen"] = m_fen;
    request["from"] = square;

    ChessRoutines routines;
    const QString reply = routines.DestinationsInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        return;
    }
    const QJsonArray found =
        ChessRoutines::ReplyObject(reply).value("destinations").toArray();
    for (const QJsonValue &value : found) {
        m_destinations.append(value.toString());
    }
}


void BoardWidget::attemptMove(const QString &from, const QString &to)
{
    QJsonObject request;
    request["fen"] = m_fen;
    request["from"] = from;
    request["to"] = to;

    ChessRoutines routines;
    QString reply = routines.ApplyMoveInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    QJsonObject payload = ChessRoutines::ReplyObject(reply);

    if (!ChessRoutines::ReplyIsOk(reply)) {
        emit statusMessage(ChessRoutines::ReplyError(reply));
        update();
        return;
    }

    if (payload.value("needs_promotion").toBool(false)) {
        const QString piece = askPromotion(to);
        if (piece.isEmpty()) {
            update();       // the user cancelled; the move never happened
            return;
        }
        request["promotion"] = piece;
        reply = routines.ApplyMoveInPython(
            QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
        payload = ChessRoutines::ReplyObject(reply);
    }

    if (!payload.value("legal").toBool(false)) {
        // Dragging a piece somewhere silly is ordinary input, not an error.
        update();
        return;
    }

    m_fen = payload.value("fen").toString();
    reloadPosition();
    setHighlights(QStringList() << from << to);
    update();

    emit movePlayed(payload.value("san").toString(),
                    payload.value("uci").toString(), m_fen);
    emit positionChanged(m_fen);
}


QString BoardWidget::askPromotion(const QString &to) const
{
    QMenu menu(const_cast<BoardWidget *>(this));
    menu.setTitle(tr("Promote to"));

    const bool white = m_sideToMove == QLatin1String("w");
    struct Choice { const char *code; const char *label; };
    const Choice choices[] = {
        {"q", QT_TR_NOOP("Queen")},  {"r", QT_TR_NOOP("Rook")},
        {"b", QT_TR_NOOP("Bishop")}, {"n", QT_TR_NOOP("Knight")},
    };
    for (const Choice &choice : choices) {
        QAction *action = menu.addAction(tr(choice.label));
        action->setData(QString::fromLatin1(choice.code));
        const QString symbol = white
            ? QString::fromLatin1(choice.code).toUpper()
            : QString::fromLatin1(choice.code);
        QSvgRenderer *renderer = PieceArtwork::instance().rendererFor(symbol);
        if (renderer) {
            QPixmap pixmap(32, 32);
            pixmap.fill(Qt::transparent);
            QPainter painter(&pixmap);
            renderer->render(&painter, QRectF(0, 0, 32, 32));
            action->setIcon(QIcon(pixmap));
        }
    }

    // Beside the promotion square, so the choice is where the eye already is.
    const QPoint corner = squareTopLeft(to);
    QAction *chosen = menu.exec(mapToGlobal(corner));
    return chosen ? chosen->data().toString() : QString();
}


void BoardWidget::commitSetupEdit()
{
    QJsonObject pieces;
    for (auto it = m_pieces.constBegin(); it != m_pieces.constEnd(); ++it) {
        pieces.insert(it.key(), it.value());
    }

    QJsonObject request;
    request["pieces"] = pieces;
    request["turn"] = m_sideToMove;

    ChessRoutines routines;
    const QString reply = routines.SetupPositionInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (ChessRoutines::ReplyIsOk(reply)) {
        const QJsonObject payload = ChessRoutines::ReplyObject(reply);
        m_fen = payload.value("fen").toString();

        // Setup is an editing state, so an illegal position is expected and
        // reported rather than refused -- a user is allowed to place the white
        // king before the black one.
        const QJsonObject report = payload.value("report").toObject();
        if (!report.value("ok").toBool(true)) {
            const QJsonArray issues = report.value("issues").toArray();
            if (!issues.isEmpty()) {
                emit statusMessage(
                    issues.first().toObject().value("message").toString());
            }
        }
    }
    update();
    emit positionChanged(m_fen);
}
