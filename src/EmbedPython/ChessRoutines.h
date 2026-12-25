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
#ifndef CHESSROUTINES_H
#define CHESSROUTINES_H

#include <cstddef>
#include <cstdint>
#include <functional>

#include <QJsonObject>
#include <QString>

/**
 * The whole C++ to chess-domain boundary.
 *
 * No chess logic lives on this side of the line. Every call goes to the core
 * in chessbook/rust, which is linked into the program, and returns whatever
 * JSON it produced. The one exception says so in its name. See chessbook/SPEC.md
 * section 2.2.
 *
 * Callers can rely on two things:
 *
 *  - the return value is always a JSON object, so there is a single parse path
 *    and no empty-string case;
 *  - that object always has "ok" and "schema". When "ok" is false, "error"
 *    carries a one-line reason and "detail" more of it where there is more.
 *
 * These calls are synchronous and may be made from any thread. They do not
 * enter the embedded interpreter, so they do not wait for it either. A search
 * holds the engine it uses; other calls run beside it.
 */
class ChessRoutines
{
public:
    /**
     * Report the core version and which chess dependencies the embedded
     * interpreter, which runs the plugins, could actually load.
     * Used by Chess > Diagnostics to turn a packaging mistake into a message
     * naming the missing module instead of an ImportError.
     */
    QString DiagnosticsInPython();

    /** Validate a FEN. Returns {"report": {...}} with structured issues. */
    QString ValidateFen(const QString &fen);

    /** Parse PGN text into serialized games. @see parse_pgn */
    QString ParsePgn(const QString &request_json);

    /**
     * Write a serialized game back out as PGN. @see game_to_pgn
     *
     * The other half of ParsePgn, so an annotation accepted in a
     * dialog reaches the file the author is editing.
     */
    QString GameToPgn(const QString &request_json);

    /**
     * Which position a caret offset in PGN text is looking at.
     * @see caret_position
     *
     * This is what makes the board in the PGN tab follow the cursor. It
     * replays the game rather than reading the text around the caret, because
     * a caret that jumped backwards past a variation cannot be resolved any
     * other way.
     */
    QString CaretPosition(const QString &request_json);

    /** Render a position as SVG. @see render_diagram */
    QString RenderDiagram(const QString &request_json);

    /**
     * The piece drawings, one standalone SVG each. @see piece_set
     *
     * The board widget asks once and caches. It is the same vector set the
     * book is typeset with, so what an author picks on screen is what the
     * reader gets.
     */
    QString PieceSet(const QString &request_json);

    // -- Board interaction -------------------------------------------------
    //
    // The board widget owns pixels and mouse events and knows no chess. Every
    // question about legality, promotion or game state comes through here, so
    // there is one implementation of the rules -- the one books are typeset
    // with -- rather than a second, subtly different one written in C++ to
    // make the dragging feel right.

    /** Pieces, side to move, legal moves and game state. @see position */
    QString Position(const QString &request_json);

    /** Where a piece may legally go. @see destinations */
    QString Destinations(const QString &request_json);

    /** Play a move and report what it was. @see apply_move */
    QString ApplyMove(const QString &request_json);

    /** Validate a position being assembled by hand. @see setup_position */
    QString SetupPosition(const QString &request_json);

    // -- Book-level --------------------------------------------------------

    /**
     * Restructure a game tree: promote, demote, delete, annotate.
     * @see edit_game
     *
     * Tree surgery is exactly the sort of code that silently loses a
     * variation, so it lives in the core where it is covered by tests.
     */
    QString EditGame(const QString &request_json);

    /**
     * Every setting a book-settings dialog can offer, and the defaults.
     * @see book_options
     *
     * Asked rather than written in C++, so a template added to the core is
     * offered by the interface without a second list going stale.
     */
    QString BookOptions(const QString &request_json);

    /** Check the chess in a book. @see validate_book */
    QString ValidateBook(const QString &request_json);

    // -- Reading diagrams out of pictures ----------------------------------

    /**
     * Read a position out of one image. @see read_diagram
     *
     * The reply carries every square with its own confidence and says, field
     * by field, whether the value was read or inferred. DiagramOCR needs both:
     * it colours the doubtful squares, and chessbook/SPEC.md section 6.3
     * forbids presenting an inferred field as though it had been read.
     */
    QString ReadDiagram(const QString &request_json);

    /**
     * Read a batch of images, worst first. @see scan_diagrams
     *
     * DiagramBatchDialog passes one image at a time so that the scan can be
     * driven a step per event-loop turn.
     */
    QString ScanDiagrams(const QString &request_json);

    /** Inventory the book's games, diagrams, notation and fonts.
     *  @see book_report */
    QString BookReport(const QString &request_json);

    /**
     * Assemble an open book as HTML, for saving or for printing to PDF.
     * @see export_book
     *
     * One assembler for both, so the file a user saves and the file the PDF is
     * made from are the same bytes.
     */
    QString ExportBook(const QString &request_json);

    /** Every chess font profile, and whether its font is here.
     *  @see font_profiles */
    QString FontProfiles(const QString &request_json);

    /** One position set in one chess font. @see font_sample */
    QString FontSample(const QString &request_json);

    /**
     * Build a whole book.
     *
     * Runs for minutes on a large book. Never call this from the UI thread.
     */
    QString BuildBook(const QString &request_json);

    // -- Engine ------------------------------------------------------------
    //
    // Analysis is the one job here that is both slow and open-ended, so it is
    // four calls rather than one: ask what work there is, do a unit of it,
    // repeat, then judge. The dialog drives that loop from the event loop,
    // which is what makes progress move and Cancel work. Same arrangement as
    // DiagramBatchDialog, for the same reason.

    /**
     * Which engines this machine has. @see engine_status
     *
     * Never fails for want of an engine: a machine with none is a normal
     * machine and comes back as "available": false. Everything the interface
     * shows about engines hangs off that flag, so absence hides the feature
     * instead of producing an error.
     */
    QString EngineStatus(const QString &request_json);

    /** Evaluate one position. @see engine_analyse */
    QString EngineAnalyse(const QString &request_json);

    /** The positions analysing a game needs. No engine started.
     *  @see engine_plan */
    QString EnginePlan(const QString &request_json);

    /** Analyse one position of a plan. @see engine_step */
    QString EngineStep(const QString &request_json);

    /**
     * Judge a game from a plan and the evaluations collected for it.
     * @see engine_review
     *
     * Pure, and deliberately separate from the searching: every threshold and
     * every suggested NAG is decided here, where a test can reach it without
     * a binary installed.
     */
    QString EngineReview(const QString &request_json);

    /** Shut the engine process down. Safe when there is none. */
    QString EngineClose();

    // -- What the windows show ---------------------------------------------

    /**
     * The rows of the move list: label, path and position of every move, each
     * after the row it belongs under. Request: {"game": {...}}.
     */
    QString MoveRows(const QString &request_json);

    /**
     * Set the symbols of several moves at once, and write the game as PGN.
     * Request: {"game": {...}, "changes": [{"path": [...], "nags": [...]}]}.
     */
    QString AnnotateGame(const QString &request_json);

    /**
     * Which games a filter keeps, as a list of booleans in "shown". Request:
     * {"games": [headers...], "filter": {"player", "event", "eco", "min_elo",
     * "from_year", "to_year"}}, where empty and zero ask for nothing.
     */
    QString FilterGames(const QString &request_json);

    /** Several PGN texts as one file. Request: {"texts": [...]}. */
    QString JoinPgn(const QString &request_json);

    /**
     * The first game of a PGN set with a book's settings, to show the design.
     * Request: {"text": "...", "spec": {...}}. A reply without a page says why
     * in "problem": "no_game" or "no_page".
     */
    QString SamplePage(const QString &request_json);

    // -- Diagrams in a chapter ---------------------------------------------
    //
    // A drawing is "fen", "alt_text" and "href", the last relative to the
    // chapter and percent-encoded.

    /** The figure of the markup contract for a drawing. */
    QString DiagramFigure(const QString &request_json);

    /**
     * Show a drawing wherever "text" shows the image file "names" spells. The
     * reply has the new "text", and "changed".
     */
    QString ReplaceImage(const QString &request_json);

    /** Add "markup" at the end of the chapter in "text". */
    QString AppendToBody(const QString &request_json);

    // -- The editor's buffer -----------------------------------------------
    //
    // Asked on every caret move and every painted line, so these read the text
    // where it is instead of sending it as JSON.

    /** Where the game at @a offset starts, and how long it is. */
    static void GameAt(const QString &text, int offset, int *start, int *length);

    /**
     * Call @a mark with the start, length and SIGIL_CHESS_ kind of each part of
     * a line of PGN. @a in_comment says that a comment was open when the line
     * began; the result says whether one is at its end.
     */
    static bool HighlightPgn(const QString &line, bool in_comment,
                             const std::function<void(int, int, int)> &mark);

    /**
     * The position a chapter shows at @a caret: that of the last data-fen at or
     * before it. Empty where there is none, or while one is being typed.
     */
    static QString FenAt(const QString &text, int caret);

    /** Where a chapter first shows @a fen, or -1. */
    static int FindFen(const QString &text, const QString &fen);

    /** True when the call reported success. */
    static bool ReplyIsOk(const QString &reply_json);

    /** The "error" field of a failed reply, or an empty string. */
    static QString ReplyError(const QString &reply_json);

    /** Parse a reply into an object, or an empty one if it will not parse. */
    static QJsonObject ReplyObject(const QString &reply_json);

private:
    /** Take over a text the core gave, and free it. */
    static QString Take(uint8_t *text, size_t length);

    /** Run a call of the Rust core. */
    static QString CallCore(const char *name, const QString &request_json);

    /**
     * Invoke sigil_chess.bridge.<function> in the embedded interpreter.
     *
     * Failures to load or call the module are converted into the same JSON
     * error shape the core uses, so callers never branch on transport versus
     * domain failure.
     */
    static QString CallBridge(const QString &function);

    static QString TransportError(const QString &function, int rv, const QString &traceback);
};

#endif // CHESSROUTINES_H
