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

static const QString CHESS_BRIDGE_MODULE = "sigil_chess.bridge";


QString ChessRoutines::DiagnosticsInPython()
{
    return CallBridge(QString("diagnostics"), QVariantList());
}


QString ChessRoutines::ValidateFenInPython(const QString &fen)
{
    QVariantList args;
    args.append(QVariant(fen));
    return CallBridge(QString("validate_fen_json"), args);
}


QString ChessRoutines::ParseEpdInPython(const QString &epd)
{
    QVariantList args;
    args.append(QVariant(epd));
    return CallBridge(QString("parse_epd_json"), args);
}


QString ChessRoutines::TranslateNotationInPython(const QString &request_json)
{
    QVariantList args;
    args.append(QVariant(request_json));
    return CallBridge(QString("translate_notation_json"), args);
}


QString ChessRoutines::ParsePgnInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("parse_pgn_json"), request_json);
}


QString ChessRoutines::GameToPgnInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("game_to_pgn_json"), request_json);
}


QString ChessRoutines::BookOptionsInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("book_options_json"), request_json);
}


QString ChessRoutines::ValidateBookInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("validate_book_json"), request_json);
}


QString ChessRoutines::BookReportInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("book_report_json"), request_json);
}


QString ChessRoutines::ReadDiagramInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("read_diagram_json"), request_json);
}


QString ChessRoutines::ScanDiagramsInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("scan_diagrams_json"), request_json);
}


QString ChessRoutines::ExportBookInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("export_book_json"), request_json);
}


QString ChessRoutines::FontProfilesInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("font_profiles_json"), request_json);
}


QString ChessRoutines::FontSampleInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("font_sample_json"), request_json);
}


QString ChessRoutines::CaretPositionInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("caret_position_json"), request_json);
}


// -- Engine ----------------------------------------------------------------

QString ChessRoutines::EngineStatusInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("engine_status_json"), request_json);
}


QString ChessRoutines::EngineAnalyseInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("engine_analyse_json"), request_json);
}


QString ChessRoutines::EnginePlanInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("engine_plan_json"), request_json);
}


QString ChessRoutines::EngineStepInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("engine_step_json"), request_json);
}


QString ChessRoutines::EngineReviewInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("engine_review_json"), request_json);
}


QString ChessRoutines::EngineCloseInPython()
{
    return CallBridgeWithJson(QString("engine_close_json"), QString("{}"));
}


QString ChessRoutines::RenderDiagramInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("render_diagram_json"), request_json);
}


QString ChessRoutines::PieceSetInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("piece_set_json"), request_json);
}


QString ChessRoutines::PositionInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("position_json"), request_json);
}


QString ChessRoutines::DestinationsInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("destinations_json"), request_json);
}


QString ChessRoutines::ApplyMoveInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("apply_move_json"), request_json);
}


QString ChessRoutines::SetupPositionInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("setup_position_json"), request_json);
}


QString ChessRoutines::EditGameInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("edit_game_json"), request_json);
}


QString ChessRoutines::ClassifyGameInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("classify_game_json"), request_json);
}


QString ChessRoutines::BuildBookInPython(const QString &request_json)
{
    return CallBridgeWithJson(QString("build_book_json"), request_json);
}


QString ChessRoutines::CallBridgeWithJson(const QString &function, const QString &request_json)
{
    QVariantList args;
    args.append(QVariant(request_json));
    return CallBridge(function, args);
}


QString ChessRoutines::CallBridge(const QString &function, const QVariantList &args)
{
    int rv = 0;
    QString traceback;

    QVariant res = EmbeddedPython::instance().runInPython(CHESS_BRIDGE_MODULE,
                                                          function,
                                                          args,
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
                     " (is python-chess installed?)";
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
    reply["error"] = QString("chess bridge unavailable: %1").arg(reason);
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
        return QString("the chess bridge returned malformed JSON");
    }
    return reply.value("error").toString();
}
