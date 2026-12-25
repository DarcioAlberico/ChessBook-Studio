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

// EmbeddedPython.h pulls in <Python.h>, and it must come before any Qt header.
// Qt defines `slots` as an empty macro; CPython's object.h declares a struct
// member of that name (PyType_Spec::slots). Qt first turns the declaration into
// a syntax error a hundred lines deep in someone else's header.
#include "EmbedPython/EmbeddedPython.h"

#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QVariant>

#include "EmbedPython/ChessRoutines.h"
#include "sigil_chess.h"

static const QString CHESS_BRIDGE_MODULE = "sigil_chess.bridge";


QString ChessRoutines::DiagnosticsInPython()
{
    return CallBridge(QString("diagnostics"));
}


QString ChessRoutines::ValidateFen(const QString &fen)
{
    QJsonObject request;
    request["text"] = fen;
    return CallCore("validate_fen", QString::fromUtf8(
        QJsonDocument(request).toJson(QJsonDocument::Compact)));
}


QString ChessRoutines::ParsePgn(const QString &request_json)
{
    return CallCore("parse_pgn", request_json);
}


QString ChessRoutines::GameToPgn(const QString &request_json)
{
    return CallCore("game_to_pgn", request_json);
}


QString ChessRoutines::BookOptions(const QString &request_json)
{
    return CallCore("book_options", request_json);
}


QString ChessRoutines::ValidateBook(const QString &request_json)
{
    return CallCore("validate_book", request_json);
}


QString ChessRoutines::BookReport(const QString &request_json)
{
    return CallCore("book_report", request_json);
}


QString ChessRoutines::ReadDiagram(const QString &request_json)
{
    return CallCore("read_diagram", request_json);
}


QString ChessRoutines::ScanDiagrams(const QString &request_json)
{
    return CallCore("scan_diagrams", request_json);
}


QString ChessRoutines::ExportBook(const QString &request_json)
{
    return CallCore("export_book", request_json);
}


QString ChessRoutines::FontProfiles(const QString &request_json)
{
    return CallCore("font_profiles", request_json);
}


QString ChessRoutines::FontSample(const QString &request_json)
{
    return CallCore("font_sample", request_json);
}


QString ChessRoutines::CaretPosition(const QString &request_json)
{
    return CallCore("caret_position", request_json);
}


// -- Engine ----------------------------------------------------------------

QString ChessRoutines::EngineStatus(const QString &request_json)
{
    return CallCore("engine_status", request_json);
}


QString ChessRoutines::EngineAnalyse(const QString &request_json)
{
    return CallCore("engine_analyse", request_json);
}


QString ChessRoutines::EnginePlan(const QString &request_json)
{
    return CallCore("engine_plan", request_json);
}


QString ChessRoutines::EngineStep(const QString &request_json)
{
    return CallCore("engine_step", request_json);
}


QString ChessRoutines::EngineReview(const QString &request_json)
{
    return CallCore("engine_review", request_json);
}


QString ChessRoutines::EngineClose()
{
    return CallCore("engine_close", QString("{}"));
}


QString ChessRoutines::RenderDiagram(const QString &request_json)
{
    return CallCore("render_diagram", request_json);
}


QString ChessRoutines::PieceSet(const QString &request_json)
{
    return CallCore("piece_set", request_json);
}


QString ChessRoutines::Position(const QString &request_json)
{
    return CallCore("position", request_json);
}


QString ChessRoutines::Destinations(const QString &request_json)
{
    return CallCore("destinations", request_json);
}


QString ChessRoutines::ApplyMove(const QString &request_json)
{
    return CallCore("apply_move", request_json);
}


QString ChessRoutines::SetupPosition(const QString &request_json)
{
    return CallCore("setup_position", request_json);
}


QString ChessRoutines::EditGame(const QString &request_json)
{
    return CallCore("edit_game", request_json);
}


QString ChessRoutines::BuildBook(const QString &request_json)
{
    return CallCore("build_book", request_json);
}


QString ChessRoutines::MoveRows(const QString &request_json)
{
    return CallCore("move_rows", request_json);
}


QString ChessRoutines::AnnotateGame(const QString &request_json)
{
    return CallCore("annotate_game", request_json);
}


QString ChessRoutines::FilterGames(const QString &request_json)
{
    return CallCore("filter_games", request_json);
}


QString ChessRoutines::JoinPgn(const QString &request_json)
{
    return CallCore("join_pgn", request_json);
}


QString ChessRoutines::SamplePage(const QString &request_json)
{
    return CallCore("sample_page", request_json);
}


QString ChessRoutines::DiagramFigure(const QString &request_json)
{
    return CallCore("diagram_figure", request_json);
}


QString ChessRoutines::ReplaceImage(const QString &request_json)
{
    return CallCore("replace_image", request_json);
}


QString ChessRoutines::AppendToBody(const QString &request_json)
{
    return CallCore("append_to_body", request_json);
}


// -- The editor's buffer ---------------------------------------------------

void ChessRoutines::GameAt(const QString &text, int offset, int *start, int *length)
{
    size_t begin = 0;
    size_t end = 0;
    sigil_chess_pgn_game_at(reinterpret_cast<const uint16_t *>(text.utf16()),
                            size_t(text.size()), size_t(qMax(0, offset)), &begin, &end);
    *start = int(begin);
    *length = int(end - begin);
}


bool ChessRoutines::HighlightPgn(const QString &line, bool in_comment,
                                 const std::function<void(int, int, int)> &mark)
{
    const auto forward = [](void *context, size_t start, size_t length, int kind) {
        const auto &mark = *static_cast<const std::function<void(int, int, int)> *>(context);
        mark(int(start), int(length), kind);
    };
    return sigil_chess_pgn_highlight(reinterpret_cast<const uint16_t *>(line.utf16()),
                                     size_t(line.size()), in_comment, forward,
                                     const_cast<std::function<void(int, int, int)> *>(&mark));
}


QString ChessRoutines::FenAt(const QString &text, int caret)
{
    size_t length = 0;
    uint8_t *fen = sigil_chess_fen_at(reinterpret_cast<const uint16_t *>(text.utf16()),
                                      size_t(text.size()), size_t(qMax(0, caret)), &length);
    return Take(fen, length);
}


int ChessRoutines::FindFen(const QString &text, const QString &fen)
{
    const QByteArray wanted = fen.toUtf8();
    size_t at = 0;
    const bool found = sigil_chess_find_fen(
        reinterpret_cast<const uint16_t *>(text.utf16()), size_t(text.size()),
        reinterpret_cast<const uint8_t *>(wanted.constData()), size_t(wanted.size()), &at);
    return found ? int(at) : -1;
}


QString ChessRoutines::Take(uint8_t *text, size_t length)
{
    const QString taken = QString::fromUtf8(reinterpret_cast<const char *>(text),
                                            qsizetype(length));
    sigil_chess_free(text, length);
    return taken;
}


QString ChessRoutines::CallCore(const char *name, const QString &request_json)
{
    const QByteArray request = request_json.toUtf8();
    size_t length = 0;
    uint8_t *reply = sigil_chess_call(
        reinterpret_cast<const uint8_t *>(name), qstrlen(name),
        reinterpret_cast<const uint8_t *>(request.constData()), size_t(request.size()),
        &length);
    return Take(reply, length);
}


QString ChessRoutines::CallBridge(const QString &function)
{
    int rv = 0;
    QString traceback;

    QVariant res = EmbeddedPython::instance().runInPython(CHESS_BRIDGE_MODULE,
                                                          function,
                                                          QVariantList(),
                                                          &rv,
                                                          traceback);
    if (rv != 0) {
        return TransportError(function, rv, traceback);
    }

    const QString reply = res.toString();
    if (reply.trimmed().isEmpty()) {
        return TransportError(function, 0, QString("the bridge returned nothing"));
    }
    return reply;
}


QString ChessRoutines::TransportError(const QString &function, int rv, const QString &traceback)
{
    // runInPython reports why it gave up through rv. Naming the cause here is
    // what makes a missing dependency diagnosable from a user's bug report.
    QString reason;
    switch (rv) {
        case -1:
            reason = "could not build the module name";
            break;
        case -2:
            reason = "could not import " + CHESS_BRIDGE_MODULE +
                     " (is the compiled core beside it?)";
            break;
        case -3:
            reason = "the bridge has no function named " + function;
            break;
        case -4:
            reason = function + " is not callable";
            break;
        default:
            reason = traceback.isEmpty() ? QString("the call failed") : traceback;
            break;
    }

    QJsonObject reply;
    reply["ok"] = false;
    reply["schema"] = 1;
    reply["error"] = QString("chess plugins unavailable: %1").arg(reason);
    reply["detail"] = traceback;
    return QString::fromUtf8(QJsonDocument(reply).toJson(QJsonDocument::Compact));
}


QJsonObject ChessRoutines::ReplyObject(const QString &reply_json)
{
    QJsonParseError parse_error;
    const QJsonDocument doc = QJsonDocument::fromJson(reply_json.toUtf8(), &parse_error);
    if (parse_error.error != QJsonParseError::NoError || !doc.isObject()) {
        return QJsonObject();
    }
    return doc.object();
}


bool ChessRoutines::ReplyIsOk(const QString &reply_json)
{
    return ReplyObject(reply_json).value("ok").toBool(false);
}


QString ChessRoutines::ReplyError(const QString &reply_json)
{
    const QJsonObject reply = ReplyObject(reply_json);
    if (reply.isEmpty()) {
        return QString("the chess core returned malformed JSON");
    }
    return reply.value("error").toString();
}
