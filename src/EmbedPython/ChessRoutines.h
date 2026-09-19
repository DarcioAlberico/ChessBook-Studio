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

#include <QJsonObject>
#include <QString>
#include <QVariantList>

/**
 * The whole C++ to chess-domain boundary.
 *
 * No chess logic lives on this side of the line. Every call here forwards to
 * sigil_chess.bridge in the embedded interpreter and returns whatever JSON it
 * produced. See chessbook/SPEC.md section 2.2.
 *
 * Callers can rely on two things:
 *
 *  - the return value is always a JSON object, even when Python could not be
 *    reached at all, so there is a single parse path and no empty-string case;
 *  - that object always has "ok" and "schema". When "ok" is false, "error"
 *    carries a one-line reason and "detail" a traceback where one exists.
 *
 * These calls are synchronous and take the interpreter lock, so a long one
 * blocks whatever thread makes it. Nothing else in Sigil enters the embedded
 * interpreter from anywhere but the interface thread, and this code follows
 * that: a long job is broken into steps driven from the event loop instead.
 * See DiagramBatchDialog, which reads one image per turn.
 *
 * Whether a worker thread would in fact work here is untested. It was tried,
 * it appeared to hang -- and the hang turned out to be something else
 * entirely, a stale copy of the Python core in the build output, which hung
 * the interface thread just as readily. By the time that was found the
 * step-per-turn version was written and verified, so it stayed. Do not read
 * the arrangement as evidence that threading is impossible; read it as
 * nobody having needed to find out.
 */
class ChessRoutines
{
public:
    /**
     * Report the core version and which chess dependencies actually loaded.
     * Used by Chess > Diagnostics to turn a packaging mistake into a message
     * naming the missing module instead of an ImportError.
     */
    QString DiagnosticsInPython();

    /** Validate a FEN. Returns {"report": {...}} with structured issues. */
    QString ValidateFenInPython(const QString &fen);

    /** Parse one EPD line. Returns {"record": {...}}. */
    QString ParseEpdInPython(const QString &epd);

    /**
     * Translate SAN tokens between languages and notation styles.
     * @param request_json {"tokens": [...], "source": "en", "target": "pt",
     *                      "figurine": false, "castling": "O-O"}
     */
    QString TranslateNotationInPython(const QString &request_json);

    /** Parse PGN text into serialized games. @see parse_pgn_json */
    QString ParsePgnInPython(const QString &request_json);

    /**
     * Write a serialized game back out as PGN. @see game_to_pgn_json
     *
     * The other half of ParsePgnInPython, so an annotation accepted in a
     * dialog reaches the file the author is editing.
     */
    QString GameToPgnInPython(const QString &request_json);

    /**
     * Which position a caret offset in PGN text is looking at.
     * @see caret_position_json
     *
     * This is what makes the board in the PGN tab follow the cursor. It
     * replays the game rather than reading the text around the caret, because
     * a caret that jumped backwards past a variation cannot be resolved any
     * other way.
     */
    QString CaretPositionInPython(const QString &request_json);

    /** Render a position as SVG. @see render_diagram_json */
    QString RenderDiagramInPython(const QString &request_json);

    /**
     * The piece drawings, one standalone SVG each. @see piece_set_json
     *
     * The board widget asks once and caches. It is the same vector set the
     * book is typeset with, so what an author picks on screen is what the
     * reader gets.
     */
    QString PieceSetInPython(const QString &request_json);

    // -- Board interaction -------------------------------------------------
    //
    // The board widget owns pixels and mouse events and knows no chess. Every
    // question about legality, promotion or game state comes through here, so
    // there is one implementation of the rules -- the one books are typeset
    // with -- rather than a second, subtly different one written in C++ to
    // make the dragging feel right.

    /** Pieces, side to move, legal moves and game state. @see position_json */
    QString PositionInPython(const QString &request_json);

    /** Where a piece may legally go. @see destinations_json */
    QString DestinationsInPython(const QString &request_json);

    /** Play a move and report what it was. @see apply_move_json */
    QString ApplyMoveInPython(const QString &request_json);

    /** Validate a position being assembled by hand. @see setup_position_json */
    QString SetupPositionInPython(const QString &request_json);

    // -- Book-level --------------------------------------------------------

    /**
     * Restructure a game tree: promote, demote, delete, annotate.
     * @see edit_game_json
     *
     * Tree surgery is exactly the sort of code that silently loses a
     * variation, so it lives in Python where it is covered by tests.
     */
    QString EditGameInPython(const QString &request_json);

    /** Opening, ending and themes for one game. @see classify_game_json */
    QString ClassifyGameInPython(const QString &request_json);

    /**
     * Every setting a book-settings dialog can offer, and the defaults.
     * @see book_options_json
     *
     * Asked rather than written in C++, so a template added to the core is
     * offered by the interface without a second list going stale.
     */
    QString BookOptionsInPython(const QString &request_json);

    /** Check the chess in a book. @see validate_book_json */
    QString ValidateBookInPython(const QString &request_json);

    // -- Reading diagrams out of pictures ----------------------------------

    /**
     * Read a position out of one image. @see read_diagram_json
     *
     * The reply carries every square with its own confidence and says, field
     * by field, whether the value was read or inferred. DiagramOCR needs both:
     * it colours the doubtful squares, and chessbook/SPEC.md section 6.3
     * forbids presenting an inferred field as though it had been read.
     */
    QString ReadDiagramInPython(const QString &request_json);

    /**
     * Read a batch of images, worst first. @see scan_diagrams_json
     *
     * DiagramBatchDialog passes one image at a time so that the scan can be
     * driven a step per event-loop turn. See the threading note above for why
     * it is not simply handed the whole book on a worker thread.
     */
    QString ScanDiagramsInPython(const QString &request_json);

    /** Inventory the book's games, diagrams, notation and fonts.
     *  @see book_report_json */
    QString BookReportInPython(const QString &request_json);

    /**
     * Assemble an open book as HTML, for saving or for printing to PDF.
     * @see export_book_json
     *
     * One assembler for both, so the file a user saves and the file the PDF is
     * made from are the same bytes.
     */
    QString ExportBookInPython(const QString &request_json);

    /** Every chess font profile, and whether its font is here.
     *  @see font_profiles_json */
    QString FontProfilesInPython(const QString &request_json);

    /** One position set in one chess font. @see font_sample_json */
    QString FontSampleInPython(const QString &request_json);

    /**
     * Build a whole book.
     *
     * Runs for minutes on a large book. Never call this from the UI thread.
     */
    QString BuildBookInPython(const QString &request_json);

    // -- Engine ------------------------------------------------------------
    //
    // Analysis is the one job here that is both slow and open-ended, so it is
    // four calls rather than one: ask what work there is, do a unit of it,
    // repeat, then judge. The dialog drives that loop from the event loop,
    // which is what makes progress move and Cancel work. Same arrangement as
    // DiagramBatchDialog, for the same reason.

    /**
     * Which engines this machine has. @see engine_status_json
     *
     * Never fails for want of an engine: a machine with none is a normal
     * machine and comes back as "available": false. Everything the interface
     * shows about engines hangs off that flag, so absence hides the feature
     * instead of producing an error.
     */
    QString EngineStatusInPython(const QString &request_json);

    /** Evaluate one position. @see engine_analyse_json */
    QString EngineAnalyseInPython(const QString &request_json);

    /** The positions analysing a game needs. No engine started.
     *  @see engine_plan_json */
    QString EnginePlanInPython(const QString &request_json);

    /** Analyse one position of a plan. @see engine_step_json */
    QString EngineStepInPython(const QString &request_json);

    /**
     * Judge a game from a plan and the evaluations collected for it.
     * @see engine_review_json
     *
     * Pure, and deliberately separate from the searching: every threshold and
     * every suggested NAG is decided here, where a test can reach it without
     * a binary installed.
     */
    QString EngineReviewInPython(const QString &request_json);

    /** Shut the engine process down. Safe when there is none. */
    QString EngineCloseInPython();

    /** True when the last call reached Python and it reported success. */
    static bool ReplyIsOk(const QString &reply_json);

    /** The "error" field of a failed reply, or an empty string. */
    static QString ReplyError(const QString &reply_json);

    /** Parse a reply into an object, or an empty one if it will not parse. */
    static QJsonObject ReplyObject(const QString &reply_json);

private:
    /**
     * Invoke sigil_chess.bridge.<function> with @a args.
     *
     * Failures to load or call the module are converted into the same JSON
     * error shape the Python side uses, so callers never branch on transport
     * versus domain failure.
     */
    QString CallBridge(const QString &function, const QVariantList &args);

    /** The common case: one JSON string in, one JSON string out. */
    QString CallBridgeWithJson(const QString &function, const QString &request_json);

    static QString TransportError(const QString &function, int rv, const QString &traceback);
};

#endif // CHESSROUTINES_H
