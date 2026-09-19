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

#include "Misc/PgnHighlighter.h"
#include "Misc/Utility.h"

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
    setCurrentBlockState(PgnNormalState);

    int index = 0;

    // A comment left open on the previous line continues here before anything
    // else is considered -- inside braces, `[` and `1.` are just text.
    if (previousBlockState() == PgnCommentState) {
        index = HighlightBraceComment(text, 0);
    }

    while (index < text.length()) {
        const QChar ch = text.at(index);

        if (ch.isSpace()) {
            ++index;
        } else if (ch == QLatin1Char('{')) {
            index = HighlightBraceComment(text, index);
        } else if (ch == QLatin1Char(';')) {
            // Rest-of-line comment: nothing after it can be anything else.
            setFormat(index, text.length() - index,
                      m_codeViewAppearance.css_comment_color);
            return;
        } else if (ch == QLatin1Char('%') && index == 0) {
            // An escape line, reserved by the PGN standard for out-of-band
            // data. Only counts in column 1, which is why the index is checked.
            setFormat(0, text.length(), m_codeViewAppearance.css_comment_color);
            return;
        } else if (ch == QLatin1Char('[')) {
            index = HighlightTagPair(text, index);
        } else if (ch == QLatin1Char('(') || ch == QLatin1Char(')')) {
            setFormat(index, 1, m_codeViewAppearance.css_selector_color);
            ++index;
        } else {
            index = HighlightToken(text, index);
        }
    }
}


int PgnHighlighter::HighlightBraceComment(const QString &text, int start)
{
    const int close = text.indexOf(QLatin1Char('}'), start);
    if (close < 0) {
        setFormat(start, text.length() - start,
                  m_codeViewAppearance.css_comment_color);
        setCurrentBlockState(PgnCommentState);
        return text.length();
    }
    setFormat(start, close - start + 1, m_codeViewAppearance.css_comment_color);
    return close + 1;
}


int PgnHighlighter::HighlightTagPair(const QString &text, int start)
{
    int index = start + 1;
    setFormat(start, 1, m_codeViewAppearance.css_selector_color);

    // Tag name.
    const int nameStart = index;
    while (index < text.length() && (text.at(index).isLetterOrNumber() ||
                                     text.at(index) == QLatin1Char('_'))) {
        ++index;
    }
    if (index > nameStart) {
        setFormat(nameStart, index - nameStart,
                  m_codeViewAppearance.css_property_color);
    }

    // Value. An unterminated quote is deliberately painted to end of line
    // rather than being silently dropped: a header that ate its closing quote
    // is a real and common PGN defect, and it should look wrong.
    while (index < text.length() && text.at(index) != QLatin1Char(']')) {
        if (text.at(index) == QLatin1Char('"')) {
            const int quoteStart = index;
            ++index;
            while (index < text.length() && text.at(index) != QLatin1Char('"')) {
                if (text.at(index) == QLatin1Char('\\') &&
                    index + 1 < text.length()) {
                    ++index;   // the standard escapes \" and \\ inside values
                }
                ++index;
            }
            if (index < text.length()) {
                ++index;   // the closing quote
            }
            setFormat(quoteStart, index - quoteStart,
                      m_codeViewAppearance.css_quote_color);
        } else {
            ++index;
        }
    }
    if (index < text.length()) {
        setFormat(index, 1, m_codeViewAppearance.css_selector_color);
        ++index;
    }
    return index;
}


int PgnHighlighter::HighlightToken(const QString &text, int start)
{
    int index = start;
    while (index < text.length() && !text.at(index).isSpace() &&
           text.at(index) != QLatin1Char('{') &&
           text.at(index) != QLatin1Char('(') &&
           text.at(index) != QLatin1Char(')') &&
           text.at(index) != QLatin1Char(';')) {
        ++index;
    }
    if (index == start) {
        return start + 1;   // never fail to advance
    }

    const int length = index - start;
    const QString token = text.mid(start, length);

    if (token == QLatin1String("1-0") || token == QLatin1String("0-1") ||
        token == QLatin1String("1/2-1/2") || token == QLatin1String("*")) {
        setFormat(start, length, m_codeViewAppearance.css_selector_color);
    } else if (token.startsWith(QLatin1Char('$'))) {
        setFormat(start, length, m_codeViewAppearance.css_value_color);
    } else if (token.at(0).isDigit()) {
        // A move number, with or without its trailing dots. Dim, because in
        // a line of analysis the numbers are scaffolding and the moves are
        // the content.
        setFormat(start, length, m_codeViewAppearance.css_comment_color);
    } else {
        setFormat(start, length, m_codeViewAppearance.css_property_color);
    }
    return index;
}
