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

#include <QDir>
#include <QEventLoop>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMarginsF>
#include <QPageLayout>
#include <QPageSize>
#include <QTemporaryDir>
#include <QTextStream>
#include <QTimer>
#include <QUrl>
#include <QWebEnginePage>
#include <QWebEngineProfile>

#include "BookManipulation/Book.h"
#include "BookManipulation/FolderKeeper.h"
#include "Chess/BookExporter.h"
#include "EmbedPython/ChessRoutines.h"
#include "ResourceObjects/OPFResource.h"
#include "ResourceObjects/Resource.h"
#include "ResourceObjects/TextResource.h"

//: Long enough for a big book on a slow machine, short enough that a hang
//: becomes a message instead of a frozen window.
static const int PDF_TIMEOUT_MS = 300000;


BookExporter::BookExporter(QObject *parent)
    : QObject(parent)
{
}


BookExporter::~BookExporter() = default;


QString BookExporter::requestFor(Book *book, const QString &mode) const
{
    QJsonObject files;
    FolderKeeper *folder = book->GetFolderKeeper();

    foreach (Resource *resource, folder->GetResourceList()) {
        const QString bookpath = resource->GetRelativePath();

        // Text where it can be read as text, base64 where it cannot. A book's
        // diagrams are SVG and go through as text; a cover photograph does not.
        QJsonObject entry;
        TextResource *text = qobject_cast<TextResource *>(resource);
        if (text) {
            entry["text"] = text->GetText();
        } else {
            QFile handle(resource->GetFullPath());
            if (!handle.open(QIODevice::ReadOnly)) {
                continue;
            }
            entry["base64"] =
                QString::fromLatin1(handle.readAll().toBase64());
        }
        files[bookpath] = entry;
    }

    // The package document is not in the resource list as text, and the
    // assembler needs it: the spine is where the reading order lives, and a
    // book assembled in file-name order is a book with its chapters shuffled.
    OPFResource *opf = book->GetOPF();
    if (opf) {
        QJsonObject entry;
        entry["text"] = opf->GetText();
        files[opf->GetRelativePath()] = entry;
    }

    QJsonObject request;
    request["files"] = files;
    request["mode"] = mode;
    request["title"] = opf ? opf->GetPrimaryBookTitle() : QString();
    request["language"] = opf ? opf->GetPrimaryBookLanguage() : QString("en");
    return QString::fromUtf8(
        QJsonDocument(request).toJson(QJsonDocument::Compact));
}


QString BookExporter::assemble(Book *book, const QString &mode, QString *error)
{
    ChessRoutines routines;
    const QString reply = routines.ExportBookInPython(requestFor(book, mode));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        if (error) {
            *error = ChessRoutines::ReplyError(reply);
        }
        return QString();
    }
    return reply;
}


bool BookExporter::exportHtmlFile(Book *book, const QString &path, QString *error)
{
    const QString reply = assemble(book, QStringLiteral("single"), error);
    if (reply.isEmpty()) {
        return false;
    }

    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    const QString html = result.value("html").toString();
    // Not just an empty string: a book with nothing in the reading order
    // assembles to a valid document with a title and no content, and writing
    // that out hands somebody a blank page and calls it success.
    if (html.isEmpty() || result.value("sections").toInt() == 0) {
        if (error) {
            *error = tr("This book has nothing in its reading order to save.");
        }
        return false;
    }

    QFile out(path);
    if (!out.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        if (error) {
            *error = tr("Could not write %1.").arg(path);
        }
        return false;
    }
    out.write(html.toUtf8());
    out.close();
    return true;
}


bool BookExporter::exportHtmlFolder(Book *book, const QString &folder, QString *error)
{
    const QString reply = assemble(book, QStringLiteral("folder"), error);
    if (reply.isEmpty()) {
        return false;
    }

    const QJsonObject whole = ChessRoutines::ReplyObject(reply);
    const QJsonObject produced = whole.value("files").toObject();
    if (produced.isEmpty() || whole.value("sections").toInt() == 0) {
        if (error) {
            *error = tr("This book has nothing in its reading order to save.");
        }
        return false;
    }

    QDir root(folder);
    for (auto it = produced.constBegin(); it != produced.constEnd(); ++it) {
        const QString relative = it.key();
        const QString target = root.filePath(relative);
        if (!root.mkpath(QFileInfo(target).absolutePath())) {
            if (error) {
                *error = tr("Could not create %1.").arg(QFileInfo(target).path());
            }
            return false;
        }
        QFile out(target);
        if (!out.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
            if (error) {
                *error = tr("Could not write %1.").arg(target);
            }
            return false;
        }
        out.write(QByteArray::fromBase64(it.value().toString().toLatin1()));
        out.close();
    }
    return true;
}


bool BookExporter::exportPdf(Book *book, const QString &path, QString *error)
{
    // "printable", not "single": the same document, but with its diagrams as
    // files beside it rather than inlined as data: URIs.
    //
    // Measured, not guessed. A 99-game book -- 10.8 MB, 491 diagrams -- took
    // over ten minutes to lay out from the single-file version and eighteen
    // seconds from this one. A data: URI is decoded inline while the document
    // is parsed, and half a thousand of them turn one parse into half a
    // thousand. The single-file version is still the right thing to *save*;
    // it is the wrong thing to hand a layout engine.
    const QString reply = assemble(book, QStringLiteral("printable"), error);
    if (reply.isEmpty()) {
        return false;
    }
    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    const QString html = result.value("html").toString();
    if (html.isEmpty() || result.value("sections").toInt() == 0) {
        if (error) {
            *error = tr("This book has nothing in its reading order to print.");
        }
        return false;
    }

    // A scratch folder that cleans itself up. The engine reads the images from
    // it while laying out and has no use for them afterwards.
    QTemporaryDir scratch;
    if (!scratch.isValid()) {
        if (error) {
            *error = tr("Could not make a temporary folder to print from.");
        }
        return false;
    }

    const QJsonObject images = result.value("images").toObject();
    for (auto it = images.constBegin(); it != images.constEnd(); ++it) {
        const QString target = scratch.filePath(it.key());
        QDir().mkpath(QFileInfo(target).absolutePath());
        QFile out(target);
        if (out.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
            out.write(QByteArray::fromBase64(it.value().toString().toLatin1()));
            out.close();
        }
    }

    const QString document = scratch.filePath(QStringLiteral("book.html"));
    QFile page_file(document);
    if (!page_file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        if (error) {
            *error = tr("Could not write the document to print.");
        }
        return false;
    }
    page_file.write(html.toUtf8());
    page_file.close();

    // An off-the-record profile: this is a one-shot render of a document the
    // user already has, and it has no business leaving a cache behind.
    QWebEngineProfile profile;
    QWebEnginePage page(&profile);

    // A4 with the margins the export stylesheet's @page also names. Both are
    // set because the engine uses this layout and the CSS is what a browser
    // would honour if somebody opened the HTML and printed it by hand; they
    // agree so the two routes give the same pages.
    const QPageLayout layout(
        QPageSize(QPageSize::A4), QPageLayout::Portrait,
        QMarginsF(16, 18, 16, 20), QPageLayout::Millimeter);

    bool loaded = false;
    bool written = false;
    QEventLoop loop;

    QObject::connect(&page, &QWebEnginePage::loadFinished,
                     [&](bool ok) {
                         loaded = ok;
                         if (!ok) {
                             loop.quit();
                             return;
                         }
                         page.printToPdf(
                             [&](const QByteArray &pdf) {
                                 if (!pdf.isEmpty()) {
                                     QFile out(path);
                                     if (out.open(QIODevice::WriteOnly |
                                                  QIODevice::Truncate)) {
                                         out.write(pdf);
                                         out.close();
                                         written = true;
                                     }
                                 }
                                 loop.quit();
                             },
                             layout);
                     });

    // A backstop against a bug here, not against a slow document: a book that
    // needs this long has something wrong with it. The figure is generous
    // because the measurement that set it -- eighteen seconds for a
    // four-hundred-page book -- was taken on one machine.
    QTimer guard;
    guard.setSingleShot(true);
    QObject::connect(&guard, &QTimer::timeout, &loop, &QEventLoop::quit);
    guard.start(PDF_TIMEOUT_MS);

    // Loaded from the scratch folder so the relative image paths resolve.
    page.load(QUrl::fromLocalFile(document));
    loop.exec();

    if (!written && error) {
        *error = loaded ? tr("The document loaded but no PDF was produced.")
                        : tr("The document could not be laid out for printing.");
    }
    return written;
}
