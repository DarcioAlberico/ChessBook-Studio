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

#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QObject>

#include "BookManipulation/Book.h"
#include "BookManipulation/FolderKeeper.h"
#include "EmbedPython/ChessRoutines.h"
#include "Importers/ImportPGN.h"
#include "Misc/Utility.h"
#include "sigil_exception.h"

//: The one file in the generated tree that has no place in an unpacked book.
//: It exists to be the first entry of a zip, stored rather than deflated, and
//: is written by the exporter at save time. `META-INF/container.xml` *is*
//: written: a fresh Book has none until an OPF is added to it, and ImportEPUB
//: reads it to find the package document. It would fall back to hunting for a
//: stray `.opf` if it were missing, and relying on that would be relying on
//: there being exactly one.
static const QStringList NOT_ON_DISK = QStringList()
    << QStringLiteral("mimetype");


ImportPGN::ImportPGN(const QString &fullfilepath)
    : ImportEPUB(fullfilepath)
{
}


void ImportPGN::ExtractContainer()
{
    if (!Utility::IsFileReadable(m_FullFilePath)) {
        throw (EPUBLoadParseError(
            QString(QObject::tr("Cannot read PGN: %1"))
                .arg(QDir::toNativeSeparators(m_FullFilePath)).toStdString()));
    }
    BuildInto(ReadGames());
}


QJsonArray ImportPGN::ReadGames()
{
    QFile file(m_FullFilePath);
    if (!file.open(QIODevice::ReadOnly)) {
        throw (EPUBLoadParseError(
            QString(QObject::tr("Cannot read PGN: %1"))
                .arg(QDir::toNativeSeparators(m_FullFilePath)).toStdString()));
    }
    // The core detects the encoding: PGN in the wild is UTF-8, UTF-8 with a
    // BOM, Latin-1 out of a 1990s ChessBase export, or Windows-1251 from a
    // Russian Chess Assistant, and player names and comments are exactly
    // where guessing wrong shows. Hand over the raw bytes; decoding here with
    // fromUtf8() would turn every Cyrillic byte into U+FFFD before the core
    // ever had a chance to look.
    const QByteArray raw = file.readAll();
    file.close();

    QJsonObject request;
    request["bytes_base64"] = QString::fromLatin1(raw.toBase64());
    request["path"] = m_FullFilePath;

    ChessRoutines routines;
    const QString reply = routines.ParsePgnInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        throw (EPUBLoadParseError(
            QString(QObject::tr("Could not read the PGN: %1"))
                .arg(ChessRoutines::ReplyError(reply)).toStdString()));
    }

    const QJsonObject report =
        ChessRoutines::ReplyObject(reply).value("report").toObject();
    const QJsonArray all = report.value("games").toArray();
    if (all.isEmpty()) {
        throw (EPUBLoadParseError(
            QString(QObject::tr("No games were found in %1."))
                .arg(QFileInfo(m_FullFilePath).fileName()).toStdString()));
    }

    // A file with one broken game still yields the other 9,999. Reporting the
    // problems as load warnings rather than swallowing them is the difference
    // between a book that is quietly missing a game and one whose author knows
    // which game to go and look at.
    const QJsonArray issues = report.value("issues").toArray();
    for (const QJsonValue &value : issues) {
        const QJsonObject issue = value.toObject();
        AddLoadWarning(QString("[%1] %2")
                           .arg(issue.value("severity").toString(),
                                issue.value("message").toString()));
    }

    if (m_Selected.isEmpty()) {
        return all;
    }
    QJsonArray chosen;
    for (int index : m_Selected) {
        if (index >= 0 && index < all.size()) {
            chosen.append(all.at(index));
        }
    }
    if (chosen.isEmpty()) {
        throw (EPUBLoadParseError(
            QString(QObject::tr("None of the selected games could be read."))
                .toStdString()));
    }
    return chosen;
}


void ImportPGN::BuildInto(const QJsonArray &games)
{
    QJsonObject spec = m_Spec;
    if (!spec.contains("title") || spec.value("title").toString().isEmpty()) {
        spec["title"] = DeriveTitle(games);
    }

    QJsonObject request;
    request["games"] = games;
    request["spec"] = spec;

    ChessRoutines routines;
    const QString reply = routines.BuildBookInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        throw (EPUBLoadParseError(
            QString(QObject::tr("Could not build a book from the PGN: %1"))
                .arg(ChessRoutines::ReplyError(reply)).toStdString()));
    }

    m_Report = ChessRoutines::ReplyObject(reply);
    const QJsonObject files = m_Report.value("files").toObject();

    // Anything that would not survive a round trip through UTF-8 -- an
    // embedded font, mostly -- comes back base64 and is named here rather than
    // being guessed at from the extension.
    QStringList binary;
    for (const QJsonValue &value : m_Report.value("binary").toArray()) {
        binary << value.toString();
    }

    const QDir root(m_ExtractedFolderPath);
    for (const QString &bookpath : files.keys()) {
        if (NOT_ON_DISK.contains(bookpath)) {
            continue;
        }
        const QString target = root.filePath(bookpath);
        const QString folder = QFileInfo(target).absolutePath();
        if (!QDir().mkpath(folder)) {
            throw (EPUBLoadParseError(
                QString(QObject::tr("Could not create %1."))
                    .arg(QDir::toNativeSeparators(folder)).toStdString()));
        }

        QFile out(target);
        if (!out.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
            throw (EPUBLoadParseError(
                QString(QObject::tr("Could not write %1."))
                    .arg(QDir::toNativeSeparators(target)).toStdString()));
        }
        const QString content = files.value(bookpath).toString();
        out.write(binary.contains(bookpath)
                      ? QByteArray::fromBase64(content.toLatin1())
                      : content.toUtf8());
        out.close();

        // ImportEPUB compares this against the manifest to report files that
        // would be silently dropped. Ours are all in the manifest -- the same
        // code generated both -- but leaving the set empty would report every
        // one of them as missing.
        m_ZipFilePaths << bookpath;
    }

    for (const QJsonValue &value : m_Report.value("warnings").toArray()) {
        AddLoadWarning(value.toString());
    }
}


QString ImportPGN::DeriveTitle(const QJsonArray &games) const
{
    // The Event tag, when every game agrees on it: a tournament bulletin is
    // named after its tournament. When they disagree the file is a collection
    // and its name is the only thing that describes the whole of it.
    QString event;
    for (const QJsonValue &value : games) {
        const QString candidate =
            value.toObject().value("headers").toObject().value("Event").toString().trimmed();
        if (candidate.isEmpty() || candidate == QLatin1String("?")) {
            event.clear();
            break;
        }
        if (event.isEmpty()) {
            event = candidate;
        } else if (event != candidate) {
            event.clear();
            break;
        }
    }
    if (!event.isEmpty()) {
        return event;
    }
    return QFileInfo(m_FullFilePath).completeBaseName();
}
