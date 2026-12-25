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

#include <QApplication>

#include "EmbedPython/ChessRoutines.h"
#include "Misc/PgnHighlighter.h"
#include "Misc/Utility.h"
#include "sigil_chess.h"

//: The only state that survives a line break. A brace comment is the one PGN
//: construct that spans lines; everything else is decided within the block.
enum PgnBlockState {
    PgnNormalState  = 0,
    PgnCommentState = 1
};

PgnHighlighter::PgnHighlighter(QObject *parent)
    : QSyntaxHighlighter(parent)
{
    SettingsStore settings;
    if (Utility::IsDarkMode()) {
        m_codeViewAppearance = settings.codeViewDarkAppearance();
    } else {
        m_codeViewAppearance = settings.codeViewAppearance();
    }
}


void PgnHighlighter::do_rehighlight()
{
    QApplication::setOverrideCursor(Qt::WaitCursor);
    rehighlight();
    QApplication::restoreOverrideCursor();
}


void PgnHighlighter::highlightBlock(const QString &text)
{
    const auto &colors = m_codeViewAppearance;
    const auto paint = [&](int start, int length, int kind) {
        switch (kind) {
            // Move numbers are dim like comments: in a line of analysis they
            // are scaffolding, and the moves are the content.
            case SIGIL_CHESS_COMMENT:
            case SIGIL_CHESS_MOVE_NUMBER:
                setFormat(start, length, colors.css_comment_color);
                break;
            case SIGIL_CHESS_STRUCTURE:
                setFormat(start, length, colors.css_selector_color);
                break;
            case SIGIL_CHESS_TAG_NAME:
            case SIGIL_CHESS_MOVE:
                setFormat(start, length, colors.css_property_color);
                break;
            case SIGIL_CHESS_TAG_VALUE:
                setFormat(start, length, colors.css_quote_color);
                break;
            case SIGIL_CHESS_NAG:
                setFormat(start, length, colors.css_value_color);
                break;
        }
    };
    const bool open = ChessRoutines::HighlightPgn(
        text, previousBlockState() == PgnCommentState, paint);
    setCurrentBlockState(open ? PgnCommentState : PgnNormalState);
}
