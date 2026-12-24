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

/**
 * MainWindow's chess half.
 *
 * These are MainWindow methods, defined here rather than in MainWindow.cpp so
 * that rebasing against upstream Sigil touches three lines of that file
 * instead of three hundred. C++ does not care which translation unit a member
 * function is defined in, and the rebase cost is the whole strategy of this
 * fork -- see chessbook/ROADMAP.md, "Arquivos existentes que serão modificados".
 */

#include "EmbedPython/ChessRoutines.h"

#include <QApplication>
#include <QDir>
#include <QFileDialog>
#include <QFileInfo>
#include <QInputDialog>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QRegularExpression>
#include <QStatusBar>
#include <QTextCursor>
#include <QTimer>

#include "BookManipulation/Book.h"
#include "BookManipulation/FolderKeeper.h"
#include "Chess/BoardWidget.h"
#include <QApplication>

#include "Chess/BookExporter.h"
#include "Chess/BookStyleDesigner.h"
#include "Chess/ChessDock.h"
#include "Chess/ChessFontManager.h"
#include "Chess/DiagramBatchDialog.h"
#include "Chess/DiagramOCRDialog.h"
#include "Chess/EnginePanel.h"
#include "Chess/EngineSettings.h"
#include "Chess/GameAnalysisDialog.h"
#include "Chess/InsertDiagramDialog.h"
#include "Chess/MoveListWidget.h"
#include "Chess/PgnImportWizard.h"
#include "Importers/ImportPGN.h"
#include "MainUI/MainWindow.h"
#include "MainUI/PreviewWindow.h"
#include "MainUI/ValidationResultsView.h"
#include "Dialogs/PluginRunner.h"
#include "Misc/KeyboardShortcutManager.h"
#include "Misc/PluginDB.h"
#include "Misc/Utility.h"
#include "ResourceObjects/HTMLResource.h"
#include "ResourceObjects/OPFResource.h"
#include "ResourceObjects/Resource.h"
#include "ResourceObjects/TextResource.h"
#include "Tabs/FlowTab.h"
#include "Tabs/ImageTab.h"
#include "Tabs/PgnTab.h"
#include "Tabs/TabManager.h"
#include "ViewEditors/CodeViewEditor.h"

static const QString CHESS_DOCK_NAME = QStringLiteral("chessdock");

//: How long a status message stays up. Long enough to read, short enough not
//: to sit there after the user has moved on.
static const int STATUS_TIMEOUT = 6000;


void MainWindow::CreateChessInterface()
{
    m_ChessDock = new ChessDock(this);
    m_ChessDock->setObjectName(CHESS_DOCK_NAME);
    addDockWidget(Qt::RightDockWidgetArea, m_ChessDock);

    // Tabbed with Preview and the TOC: all three answer "what am I looking
    // at", and a fourth permanently visible pane would crowd the editor.
    if (m_PreviewWindow) {
        tabifyDockWidget(m_PreviewWindow, m_ChessDock);
    }
    m_ChessDock->hide();

    // -- Menu --------------------------------------------------------------
    // Built in code rather than in main.ui, because a .ui file is a single
    // XML blob and every upstream change to it would conflict.
    //
    // The shape is chessbook/SPEC.md section 9.5. Actions the roadmap has not
    // reached yet are absent rather than greyed out: a menu of disabled items
    // reads as a broken program, and an empty submenu reads as one too.
    QMenu *chess = new QMenu(tr("&Chess"), this);
    KeyboardShortcutManager &shortcuts = KeyboardShortcutManager::instance();

    //: Add an action, wire it to a slot, and make it rebindable. Every entry
    //: in this menu goes through here so none of them can be forgotten in the
    //: shortcut editor.
    const auto add = [&](QMenu *menu, const QString &text, const char *id,
                         void (MainWindow::*slot)(),
                         const QKeySequence &shortcut = QKeySequence()) {
        QAction *action = menu->addAction(text);
        connect(action, &QAction::triggered, this, slot);
        if (!shortcut.isEmpty()) {
            action->setShortcut(shortcut);
        }
        shortcuts.registerAction(this, action, QString::fromLatin1(id));
        return action;
    };

    add(chess, tr("Insert &Diagram..."), "MainWindow.ChessInsertDiagram",
        &MainWindow::ChessInsertDiagram, QKeySequence("Ctrl+Shift+D"));
    add(chess, tr("Convert &Selection to Diagram"),
        "MainWindow.ChessSelectionToDiagram", &MainWindow::ChessSelectionToDiagram);
    add(chess, tr("&Copy Position as FEN"), "MainWindow.ChessCopyFen",
        &MainWindow::ChessCopyFen);

    chess->addSeparator();

    add(chess, tr("&Import PGN..."), "MainWindow.ChessImportPgn",
        &MainWindow::ChessImportPgn);
    add(chess, tr("&Export PGN..."), "MainWindow.ChessExportPgn",
        &MainWindow::ChessExportPgn);
    add(chess, tr("&Rebuild Book from PGN"), "MainWindow.ChessBuildBook",
        &MainWindow::ChessBuildBook);
    add(chess, tr("&Translate Book..."), "MainWindow.ChessTranslateBook",
        &MainWindow::ChessTranslateBook);

    QMenu *saveAs = chess->addMenu(tr("Save Boo&k As"));
    add(saveAs, tr("Single &HTML File..."), "MainWindow.ChessExportHtml",
        &MainWindow::ChessExportHtml);
    add(saveAs, tr("Folder of HTML..."), "MainWindow.ChessExportHtmlFolder",
        &MainWindow::ChessExportHtmlFolder);
    add(saveAs, tr("&PDF..."), "MainWindow.ChessExportPdf",
        &MainWindow::ChessExportPdf);

    chess->addSeparator();

    QMenu *notation = chess->addMenu(tr("&Notation"));
    add(notation, tr("Convert Notation of &Selection..."),
        "MainWindow.ChessConvertNotation", &MainWindow::ChessConvertNotation);

    QMenu *diagrams = chess->addMenu(tr("Dia&grams"));
    add(diagrams, tr("&Regenerate All Diagrams"),
        "MainWindow.ChessRegenerateDiagrams",
        &MainWindow::ChessRegenerateDiagrams);
    diagrams->addSeparator();
    add(diagrams, tr("&Read Diagram from Image..."),
        "MainWindow.ChessReadDiagram", &MainWindow::ChessReadDiagram);
    add(diagrams, tr("Read &All Diagrams in Book..."),
        "MainWindow.ChessReadAllDiagrams", &MainWindow::ChessReadAllDiagrams);

    chess->addSeparator();

    // -- Analysis ----------------------------------------------------------
    // Built now and hidden until the core confirms this machine has an engine
    // (ChessRefreshEngine, below). ChessBook Studio ships no engine, and a
    // menu whose every entry answers "there is no engine" is worse than no
    // menu -- chessbook/ROADMAP.md Phase 6.
    m_ChessAnalysisMenu = chess->addMenu(tr("&Analysis"));
    add(m_ChessAnalysisMenu, tr("Analyse &Position"),
        "MainWindow.ChessAnalysePosition", &MainWindow::ChessAnalysePosition);
    add(m_ChessAnalysisMenu, tr("Analyse &Game..."),
        "MainWindow.ChessAnalyseGame", &MainWindow::ChessAnalyseGame);
    m_ChessAnalysisMenu->menuAction()->setVisible(false);

    chess->addSeparator();

    add(chess, tr("Manage Chess &Fonts..."), "MainWindow.ChessFontManager",
        &MainWindow::ChessManageFonts);
    // Always here, whether or not an engine was found: it is how a user points
    // at the one they just installed, so hiding it would make the feature
    // unreachable on exactly the machines that need it.
    add(chess, tr("Chess &Engine..."), "MainWindow.ChessEngineSetup",
        &MainWindow::ChessEngineSetup);
    add(chess, tr("Book &Style..."), "MainWindow.ChessBookStyle",
        &MainWindow::ChessBookStyle);
    add(chess, tr("&Validate Chess"), "MainWindow.ChessValidate",
        &MainWindow::ChessValidate);

    chess->addSeparator();

    QAction *flip = chess->addAction(tr("&Flip Board"));
    connect(flip, &QAction::triggered, m_ChessDock, &ChessDock::flipBoard);
    shortcuts.registerAction(this, flip, "MainWindow.ChessFlipBoard");

    QAction *showDock = m_ChessDock->toggleViewAction();
    showDock->setText(tr("Show Chess &Pane"));
    chess->addAction(showDock);
    shortcuts.registerAction(this, showDock, "MainWindow.ChessDock");

    chess->addSeparator();

    add(chess, tr("&Diagnostics..."), "MainWindow.ChessDiagnostics",
        &MainWindow::ChessDiagnostics);

    // Before Help, which is conventionally last.
    menuBar()->insertMenu(ui.menuHelp->menuAction(), chess);
    ui.menuView->addAction(showDock);

    connect(m_ChessDock, &ChessDock::statusMessage, this,
            [this](const QString &message) {
                statusBar()->showMessage(message, STATUS_TIMEOUT);
            });
    connect(m_ChessDock, &ChessDock::positionActivated,
            this, &MainWindow::ChessLocateInDocument);

    // Clicking a move in the preview puts it on the board. The preview is
    // where an author reads the book, so this is where "what position is this"
    // gets asked most often.
    if (m_PreviewWindow) {
        connect(m_PreviewWindow, &PreviewWindow::ChessPositionClicked,
                this, [this](const QString &fen) {
                    if (fen.isEmpty()) {
                        return;
                    }
                    m_ChessDock->show();
                    m_ChessDock->raise();
                    m_ChessDock->syncToFen(fen);
                });
    }

    // Deferred: looking for an engine means handshaking every candidate
    // binary, and doing that while the main window is still being built would
    // add a visible pause to startup for a feature most sessions never use.
    QTimer::singleShot(0, this, &MainWindow::ChessRefreshEngine);
}


// --------------------------------------------------------------------------
// Engine -- chessbook/ROADMAP.md Phase 6
// --------------------------------------------------------------------------

void MainWindow::ChessRefreshEngine()
{
    const EngineSettings settings = EngineSettings::load();

    QJsonObject request;
    request["path"] = settings.path;
    QJsonArray arguments;
    foreach (const QString &argument, settings.args) {
        arguments.append(argument);
    }
    request["args"] = arguments;
    // The cheap question. A full probe of every candidate is what the setup
    // dialog does, once, when the user is looking at it.
    request["probe_all"] = settings.path.isEmpty();

    ChessRoutines routines;
    const QString reply = routines.EngineStatusInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));

    bool available = false;
    if (ChessRoutines::ReplyIsOk(reply)) {
        available = ChessRoutines::ReplyObject(reply).value("available").toBool(false);
    }

    if (m_ChessAnalysisMenu) {
        m_ChessAnalysisMenu->menuAction()->setVisible(available);
    }
    if (m_ChessDock) {
        m_ChessDock->setEngineAvailable(available);
        if (EnginePanel *panel = m_ChessDock->enginePanel()) {
            panel->reloadSettings();
        }
    }
}


void MainWindow::ChessEngineSetup()
{
    EngineSetupDialog dialog(this);
    if (dialog.exec() != QDialog::Accepted) {
        return;
    }
    ChessRefreshEngine();
    statusBar()->showMessage(tr("Engine settings saved."), STATUS_TIMEOUT);
}


void MainWindow::ChessAnalysePosition()
{
    m_ChessDock->show();
    m_ChessDock->raise();
    if (EnginePanel *panel = m_ChessDock->enginePanel()) {
        // A toggle rather than a switch-on: the menu entry and the button in
        // the pane are the same control, and one that only ever turned it on
        // would leave the keyboard shortcut unable to turn it off.
        panel->setRunning(!panel->isRunning());
    }
}


/**
 * The game to analyse, and where it came from.
 *
 * A PGN tab is the answer whenever there is one: the caret is already inside a
 * game, the file has the whole tree with its comments and variations, and an
 * accepted annotation can be written back into it. The chess pane is the
 * fallback, and carries a game only when something put one there.
 */
QJsonObject MainWindow::ChessGameToAnalyse(PgnTab **source, int *start, int *length,
                                           QString *whyNotWritable)
{
    *source = nullptr;

    PgnTab *tab = qobject_cast<PgnTab *>(GetCurrentContentTab());
    if (tab) {
        const QString text = tab->currentGameText(start, length);
        if (!text.trimmed().isEmpty()) {
            QJsonObject request;
            request["text"] = text;

            ChessRoutines routines;
            const QString reply = routines.ParsePgnInPython(
                QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
            if (ChessRoutines::ReplyIsOk(reply)) {
                const QJsonObject report =
                    ChessRoutines::ReplyObject(reply).value("report").toObject();
                const QJsonArray games = report.value("games").toArray();
                if (!games.isEmpty()) {
                    // Applying rewrites the whole range from what was read, so
                    // a range that was not read whole may be looked at but not
                    // written back: the unread moves would vanish.
                    if (games.size() > 1) {
                        *whyNotWritable =
                            tr("There is no blank line between this game and the "
                               "next, so they cannot be told apart in the file. "
                               "The first one will be analysed.");
                    } else if (!report.value("lossless").toBool(false)) {
                        *whyNotWritable =
                            tr("Part of this game could not be read, probably "
                               "because of a mistyped or illegal move. It can be "
                               "analysed as far as it was read.");
                    } else {
                        *source = tab;
                    }
                    return games.first().toObject();
                }
            }
        }
        *whyNotWritable =
            tr("No game could be read where the cursor is. The game on the "
               "chess panel will be analysed instead.");
    }
    return m_ChessDock->game();
}


void MainWindow::ChessAnalyseGame()
{
    PgnTab *source = nullptr;
    int gameStart = 0;
    int gameLength = 0;
    QString whyNotWritable;
    const QJsonObject game = ChessGameToAnalyse(
        &source, &gameStart, &gameLength, &whyNotWritable);

    if (game.value("moves").toArray().isEmpty()) {
        QMessageBox::information(
            this, tr("Analyse Game"),
            tr("There is no game to analyse.\n\n"
               "Open a .pgn from the book and put the cursor in the game you "
               "want looked at."));
        return;
    }

    if (!whyNotWritable.isEmpty()) {
        QMessageBox::warning(
            this, tr("Analyse Game"),
            whyNotWritable + "\n\n" +
                tr("Annotations will not be written into the file until that is "
                   "corrected."));
    }

    GameAnalysisDialog dialog(game, this);
    connect(&dialog, &GameAnalysisDialog::positionRequested,
            m_ChessDock, &ChessDock::syncToFen);
    if (dialog.exec() != QDialog::Accepted) {
        return;
    }

    const QList<GameAnalysisDialog::NagChange> accepted = dialog.acceptedNags();
    const QStringList diagrams = dialog.acceptedDiagrams();
    if (accepted.isEmpty() && diagrams.isEmpty()) {
        statusBar()->showMessage(tr("Nothing was applied."), STATUS_TIMEOUT);
        return;
    }

    // Each accepted suggestion goes through the same tree edit the move list
    // uses, one at a time, feeding the edited game back in. Paths are stable
    // across a NAG change -- it does not restructure anything -- so they do
    // not have to be recomputed between steps.
    QJsonObject edited = game;
    int applied = 0;
    ChessRoutines routines;
    foreach (const GameAnalysisDialog::NagChange &change, accepted) {
        QJsonArray path;
        foreach (int step, change.path) {
            path.append(step);
        }
        QJsonArray nags;
        foreach (int nag, change.nags) {
            nags.append(nag);
        }

        QJsonObject request;
        request["game"] = edited;
        request["operation"] = "nags";
        request["path"] = path;
        request["nags"] = nags;

        const QString reply = routines.EditGameInPython(
            QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
        if (!ChessRoutines::ReplyIsOk(reply)) {
            continue;
        }
        const QJsonObject result =
            ChessRoutines::ReplyObject(reply).value("result").toObject();
        if (!result.value("ok").toBool(false)) {
            continue;
        }
        edited = result.value("game").toObject();
        ++applied;
    }

    if (applied > 0) {
        // The board and the move tree, so the annotations are there to look at.
        m_ChessDock->setGame(edited);

        // And back into the file, when the game came from one. Without this the
        // annotations live in a panel until the window closes, which is not
        // what anybody means by "apply".
        if (source && gameLength > 0) {
            QJsonObject request;
            request["game"] = edited;

            const QString reply = routines.GameToPgnInPython(
                QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
            if (ChessRoutines::ReplyIsOk(reply)) {
                const QString pgn =
                    ChessRoutines::ReplyObject(reply).value("pgn").toString();
                if (!pgn.isEmpty()) {
                    // The trailing blank line the original had, so the games in
                    // the file stay separated by one and the next analysis finds
                    // the same boundaries.
                    source->replaceRange(gameStart, gameLength,
                                         pgn.trimmed() + QLatin1String("\n\n"));
                }
            }
        }
    }

    int inserted = 0;
    if (!diagrams.isEmpty()) {
        inserted = ChessInsertAnalysisDiagrams(diagrams);
    }

    statusBar()->showMessage(
        tr("%1 annotation(s) applied, %2 diagram(s) inserted.")
            .arg(applied).arg(inserted),
        STATUS_TIMEOUT);
}


// --------------------------------------------------------------------------
// Diagnostics
// --------------------------------------------------------------------------

void MainWindow::ChessDiagnostics()
{
    ChessRoutines routines;
    const QString reply = routines.DiagnosticsInPython();

    if (!ChessRoutines::ReplyIsOk(reply)) {
        QMessageBox::warning(this, tr("Chess Diagnostics"),
                             tr("The chess core could not be reached.\n\n%1")
                                 .arg(ChessRoutines::ReplyError(reply)));
        return;
    }

    const QJsonObject payload = ChessRoutines::ReplyObject(reply);
    QStringList lines;
    lines << tr("Core version: %1").arg(payload.value("core_version").toString());
    lines << tr("Python: %1").arg(payload.value("python").toString());
    lines << QString();

    // Naming the module that failed is the whole point: a packaging mistake
    // should read as "fontTools is missing" and not as an ImportError.
    for (const QJsonValue &value : payload.value("dependencies").toArray()) {
        const QJsonObject entry = value.toObject();
        const QString name = entry.value("name").toString();
        if (entry.value("present").toBool(false)) {
            lines << tr("%1 %2").arg(name, entry.value("version").toString());
        } else if (entry.value("required").toBool(false)) {
            lines << tr("%1 MISSING - required").arg(name);
        } else {
            lines << tr("%1 not installed - optional").arg(name);
        }
    }

    QMessageBox::information(this, tr("Chess Diagnostics"), lines.join(QChar('\n')));
}


// --------------------------------------------------------------------------
// Diagrams
// --------------------------------------------------------------------------

void MainWindow::ChessInsertDiagram()
{
    FlowTab *tab = qobject_cast<FlowTab *>(GetCurrentContentTab());
    if (!tab) {
        statusBar()->showMessage(tr("Open an XHTML file to insert a diagram into."),
                                 STATUS_TIMEOUT);
        return;
    }

    // Opens on whatever the chess dock is showing, so "insert the position I
    // am looking at" is one click and everything else is a change to it.
    InsertDiagramDialog dialog(m_ChessDock->fen(), this);
    if (dialog.exec() != QDialog::Accepted) {
        return;
    }
    if (dialog.svg().isEmpty()) {
        statusBar()->showMessage(tr("There was no diagram to insert."),
                                 STATUS_TIMEOUT);
        return;
    }

    ChessDiagram diagram;
    diagram.fen = dialog.fen();
    diagram.altText = dialog.altText();
    diagram.bookpath = ChessAddDiagramFile(dialog.svg(), dialog.cacheKey());
    tab->InsertFile(ChessFigure(diagram, tab->GetLoadedResource()));
    statusBar()->showMessage(tr("Diagram inserted."), STATUS_TIMEOUT);
}


// --------------------------------------------------------------------------
// Reading diagrams out of pictures
// --------------------------------------------------------------------------

/**
 * A text file the book did not have, loaded as well as added.
 *
 * AddContentFileToFolder leaves a text resource unloaded, and an unloaded one
 * reads back as an empty string until somebody opens it in a tab.
 */
static void AddLoadedTextFile(FolderKeeper *folder, const QString &text,
                              const QString &extension, const QString &mimetype,
                              const QString &bookpath)
{
    const QString temporary = Utility::GetTemporaryFileNameWithExtension(extension);
    Utility::WriteUnicodeTextFile(text, temporary);
    TextResource *added = qobject_cast<TextResource *>(
        folder->AddContentFileToFolder(temporary, true, mimetype, bookpath));
    if (added) {
        added->InitialLoad();
    }
}


/**
 * Put a rendered diagram in the book, where this book keeps its images, and
 * return its book path.
 *
 * Named by content, so inserting the same position twice adds one file and the
 * second insert reuses it rather than renumbering anything.
 */
QString MainWindow::ChessAddDiagramFile(const QString &svg, const QString &cacheKey)
{
    FolderKeeper *folder = m_Book->GetFolderKeeper();
    const QString images = folder->GetDefaultFolderForGroup("Images");
    const QString basename = QString("dg_%1.svg").arg(cacheKey);
    const QString bookpath = images.isEmpty() ? basename : images + "/" + basename;
    if (!folder->GetResourceByBookPathNoThrow(bookpath)) {
        AddLoadedTextFile(folder, svg, ".svg", "image/svg+xml", bookpath);
    }
    return bookpath;
}


/** The markup contract's figure for *diagram*, linked from *document*. */
QString MainWindow::ChessFigure(const ChessDiagram &diagram, const Resource *document) const
{
    // One arg() call: the values are not scanned for more place markers.
    return QString(
        "<figure class=\"cb-diagram\" data-fen=\"%1\" data-mode=\"svg\">%2</figure>")
        .arg(diagram.fen.toHtmlEscaped(), ChessDiagramImage(diagram, document));
}


QString MainWindow::ChessDiagramImage(const ChessDiagram &diagram,
                                      const Resource *document) const
{
    const QString href = Utility::URLEncodePath(Utility::buildRelativePath(
        document->GetRelativePath(), diagram.bookpath));
    return QString("<img class=\"cb-svg\" src=\"%1\" alt=\"%2\"/>")
        .arg(href.toHtmlEscaped(), diagram.altText.toHtmlEscaped());
}


/** Render *fen* and put the SVG in the book. No bookpath when it failed. */
MainWindow::ChessDiagram MainWindow::ChessDiagramFor(const QString &fen)
{
    ChessDiagram diagram;
    diagram.fen = fen;

    QJsonObject request;
    request["fen"] = fen;

    ChessRoutines routines;
    const QString reply = routines.RenderDiagramInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        return diagram;
    }

    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    const QString svg = result.value("svg").toString();
    if (!svg.isEmpty()) {
        diagram.altText = result.value("alt_text").toString();
        diagram.bookpath =
            ChessAddDiagramFile(svg, result.value("cache_key").toString());
    }
    return diagram;
}


/**
 * Insert the diagrams an analysis suggested; returns how many went in.
 *
 * In an open XHTML file they go where the cursor is, because there is no way
 * to know where in the prose an author wants them. The game usually came from
 * a PGN tab, though, and then there is no such cursor: the author names the
 * file, and they go at its end, together, ready to be moved.
 */
int MainWindow::ChessInsertAnalysisDiagrams(const QStringList &fens)
{
    FlowTab *tab = qobject_cast<FlowTab *>(GetCurrentContentTab());
    HTMLResource *chosen = nullptr;
    if (!tab) {
        QMap<QString, HTMLResource *> documents;
        for (HTMLResource *html : m_Book->GetHTMLResources()) {
            documents.insert(html->GetRelativePath(), html);
        }
        bool accepted = false;
        const QString name = QInputDialog::getItem(
            this, tr("Analyse Game"),
            tr("Add the diagrams at the end of which file?"),
            documents.keys(), 0, false, &accepted);
        chosen = accepted ? documents.value(name) : nullptr;
        if (!chosen) {
            return 0;
        }
    }

    QStringList figures;
    foreach (const QString &fen, fens) {
        const ChessDiagram diagram = ChessDiagramFor(fen);
        if (!diagram.bookpath.isEmpty()) {
            figures << ChessFigure(diagram, tab ? tab->GetLoadedResource() : chosen);
        }
    }
    if (figures.isEmpty()) {
        return 0;
    }

    if (tab) {
        tab->InsertFile(figures.join(QChar('\n')));
        return figures.size();
    }
    QString text = chosen->GetText();
    const qsizetype end = text.lastIndexOf(QLatin1String("</body>"), -1, Qt::CaseInsensitive);
    if (end < 0) {
        return 0;
    }
    chosen->SetText(text.insert(end, figures.join(QChar('\n')) + QChar('\n')));
    m_Book->SetModified();
    return figures.size();
}


/**
 * Replace every match by *replacement*, keeping what group 1 captured.
 *
 * QString::replace would read a backslash in the alt text as a reference, and
 * several images in one paragraph need the paragraph's start matched afresh.
 */
static void ReplaceLiterally(QString *text, const QRegularExpression &pattern,
                             const QString &replacement)
{
    qsizetype from = 0;
    QRegularExpressionMatch match;
    while ((match = pattern.match(*text, from)).hasMatch()) {
        const QString kept = match.captured(1);
        text->replace(match.capturedStart(), match.capturedLength(), kept + replacement);
        from = kept.isEmpty() ? match.capturedStart() + replacement.size()
                              : match.capturedStart();
    }
}


/**
 * Swap every use of a raster image for a real diagram of *fen*.
 *
 * Returns how many references were rewritten. The raster itself is left in the
 * book: unpicking a resource by hand risks leaving a manifest that disagrees
 * with the files, and Sigil already has a tested tool for exactly this --
 * Tools > Delete Unused Media Files -- which is offered once the references
 * are gone rather than duplicated here badly.
 */
int MainWindow::ChessReplaceImageWithDiagram(const QString &imageBookPath,
                                              const QString &fen)
{
    const ChessDiagram diagram = ChessDiagramFor(fen);
    if (diagram.bookpath.isEmpty()) {
        return 0;
    }

    const QString rasterName = imageBookPath.section(QChar('/'), -1);
    // The second case is an image that already is this very drawing.
    if (rasterName.isEmpty() || rasterName == diagram.bookpath.section(QChar('/'), -1)) {
        return 0;
    }

    // Any <img> whose src is this file, however the document spells the path to
    // it. Matching on the name rather than the whole path is what makes this
    // work across documents at different depths; the name has to be whole,
    // though, or "1.png" would claim "11.png" too.
    const QString image =
        QString("<img\\b[^>]*\\bsrc\\s*=\\s*[\"'](?:[^\"']*/)?(?:%1|%2)[\"'][^>]*>")
            .arg(QRegularExpression::escape(rasterName),
                 QRegularExpression::escape(Utility::URLEncodePath(rasterName)));
    // A figure is not allowed inside a paragraph. One that only held the image
    // is replaced with it, unless it has an id something may link to; there,
    // and in the middle of a sentence, the image stays an image, pointing at
    // the new drawing.
    const QRegularExpression alone(
        QString("<p\\b(?![^>]*\\sid\\s*=)[^>]*>\\s*%1\\s*</p>").arg(image),
        QRegularExpression::CaseInsensitiveOption);
    const QRegularExpression inside(
        QString("(<p\\b[^>]*>(?:(?!</p>).)*?)%1").arg(image),
        QRegularExpression::CaseInsensitiveOption |
            QRegularExpression::DotMatchesEverythingOption);
    const QRegularExpression loose(image, QRegularExpression::CaseInsensitiveOption);

    int rewritten = 0;
    for (HTMLResource *html : m_Book->GetHTMLResources()) {
        const QString before = html->GetText();
        const QString figure = ChessFigure(diagram, html);
        const QString inlineImage = ChessDiagramImage(diagram, html).replace(
            QLatin1String("<img "),
            QString("<img data-fen=\"%1\" ").arg(diagram.fen.toHtmlEscaped()));
        QString after = before;
        ReplaceLiterally(&after, alone, figure);
        ReplaceLiterally(&after, inside, inlineImage);
        ReplaceLiterally(&after, loose, figure);
        if (after != before) {
            html->SetText(after);
            ++rewritten;
        }
    }
    return rewritten;
}


void MainWindow::ChessReadDiagram()
{
    QString imagePath;
    QString bookPath;
    if (ImageTab *tab = qobject_cast<ImageTab *>(GetCurrentContentTab())) {
        imagePath = tab->GetLoadedResource()->GetFullPath();
        bookPath = tab->GetLoadedResource()->GetRelativePath();
    }
    if (imagePath.isEmpty()) {
        imagePath = QFileDialog::getOpenFileName(
            this, tr("Read Diagram from Image"), QString(),
            tr("Images (*.png *.jpg *.jpeg *.gif *.bmp *.tif *.tiff *.webp)"));
    }
    if (imagePath.isEmpty()) {
        return;
    }

    DiagramOCRDialog dialog(imagePath, QString(), this);
    dialog.offerReplacement(!bookPath.isEmpty());
    if (dialog.exec() != QDialog::Accepted) {
        return;
    }

    if (dialog.replacesImage()) {
        const int files = ChessReplaceImageWithDiagram(bookPath, dialog.fen());
        if (files > 0) {
            m_Book->SetModified(true);
            ResourcesAddedOrDeletedOrMoved();
            statusBar()->showMessage(
                tr("Image replaced by the diagram in %n file(s).", "", files),
                STATUS_TIMEOUT);
            return;
        }
    }

    FlowTab *tab = qobject_cast<FlowTab *>(GetCurrentContentTab());
    if (!tab) {
        // No document to write into, so the position goes to the board, where
        // it is still worth having: it can be inserted from there in one step.
        m_ChessDock->setFen(dialog.fen());
        statusBar()->showMessage(
            tr("Position read. Open an XHTML file to insert it as a diagram."),
            STATUS_TIMEOUT);
        return;
    }

    const ChessDiagram diagram = ChessDiagramFor(dialog.fen());
    if (diagram.bookpath.isEmpty()) {
        statusBar()->showMessage(tr("The diagram could not be rendered."),
                                 STATUS_TIMEOUT);
        return;
    }

    tab->InsertFile(ChessFigure(diagram, tab->GetLoadedResource()));
    statusBar()->showMessage(tr("Diagram inserted."), STATUS_TIMEOUT);
}


void MainWindow::ChessReadAllDiagrams()
{
    QList<DiagramBatchDialog::Candidate> candidates;
    for (Resource *resource : m_Book->GetFolderKeeper()->GetResourceListByType(
             Resource::ImageResourceType)) {
        DiagramBatchDialog::Candidate candidate;
        candidate.bookpath = resource->GetRelativePath();
        candidate.path = resource->GetFullPath();
        candidate.bytes = QFileInfo(candidate.path).size();
        candidates << candidate;
    }

    if (candidates.isEmpty()) {
        QMessageBox::information(
            this, tr("Read All Diagrams"),
            tr("This book has no raster images to read."));
        return;
    }

    DiagramBatchDialog dialog(candidates, this);
    if (dialog.exec() != QDialog::Accepted) {
        return;
    }

    const QList<DiagramBatchDialog::Accepted> chosen = dialog.accepted();
    if (chosen.isEmpty()) {
        statusBar()->showMessage(tr("No diagrams were replaced."), STATUS_TIMEOUT);
        return;
    }

    int replaced = 0;
    int references = 0;
    for (const DiagramBatchDialog::Accepted &one : chosen) {
        const int changed = ChessReplaceImageWithDiagram(one.bookpath, one.fen);
        if (changed > 0) {
            ++replaced;
            references += changed;
        }
    }

    m_Book->SetModified(true);
    ResourcesAddedOrDeletedOrMoved();

    QMessageBox::information(
        this, tr("Read All Diagrams"),
        tr("%n diagram(s) replaced across %1 file(s).\n\n"
           "The original images are still in the book. Use "
           "Tools > Delete Unused Media Files to remove the ones nothing "
           "refers to any more.", "", replaced).arg(references));
}


void MainWindow::ChessCopyFen()
{
    m_ChessDock->copyFen();
}


// --------------------------------------------------------------------------
// PGN
// --------------------------------------------------------------------------

void MainWindow::ChessImportPgn()
{
    const QString path = QFileDialog::getOpenFileName(
        this, tr("Import PGN"), m_LastFolderOpen,
        tr("Chess games (*.pgn);;All files (*)"));
    if (path.isEmpty()) {
        return;
    }

    // The wizard reads the file itself, headers only and off the UI thread, so
    // a database of several thousand games opens rather than appearing to
    // hang. It returns which games to build and what to build them into.
    PgnImportWizard wizard(path, this);
    if (wizard.exec() != QDialog::Accepted) {
        return;
    }
    const QList<int> chosen = wizard.selectedGames();
    if (chosen.isEmpty()) {
        statusBar()->showMessage(tr("No games were selected."), STATUS_TIMEOUT);
        return;
    }

    if (!MaybeSaveDialogSaysProceed()) {
        return;   // the current book has unsaved changes and they are theirs
    }

    // Not routed through LoadFile: that goes via ImporterFactory, which has
    // nowhere to put the wizard's answers. What else it does is repeated here,
    // so the chess path stays inside the chess file.
    QApplication::setOverrideCursor(Qt::WaitCursor);
    try {
        ImportPGN importer(path);
        importer.SetBookSpec(wizard.bookSpec());
        importer.SetSelectedGames(chosen);

        // Built before the open book is given up: if it throws, that book is
        // still here, still marked as having unsaved changes.
        const QSharedPointer<Book> built = importer.GetBook();
        m_Book->SetModified(false);
        SetNewBook(built);
        m_LastOpenFileWarnings.append(importer.GetLoadWarnings());
        ShowLastOpenFileWarnings();

        m_LastFolderOpen = QFileInfo(path).absolutePath();
        m_SaveACopyFilename = "";
        // Deliberately untitled: the book came from a PGN, and offering to
        // save an EPUB over somebody's game file is not a default worth having.
        UpdateUiWithCurrentFile(QString());
        m_Book->SetModified(true);
        QApplication::restoreOverrideCursor();

        const QJsonObject report = importer.BuildReport();
        statusBar()->showMessage(
            tr("Built %1 game(s) into %2 chapter(s), %3 diagram(s).")
                .arg(report.value("game_count").toInt())
                .arg(report.value("chapter_count").toInt())
                .arg(report.value("diagram_count").toInt()),
            STATUS_TIMEOUT);
    } catch (std::exception &problem) {
        QApplication::restoreOverrideCursor();
        QMessageBox::warning(this, tr("Import PGN"),
                             QString::fromUtf8(problem.what()));
    }
}


void MainWindow::ChessExportPgn()
{
    // The games the book was built from, which it carries under chess/games/.
    // Reassembling them from the typeset chapters would be possible and would
    // lose every header the layout does not print.
    QStringList sources;
    FolderKeeper *folder = m_Book->GetFolderKeeper();
    foreach (Resource *resource, folder->GetResourceList()) {
        if (resource->Type() != Resource::PgnResourceType) {
            continue;
        }
        TextResource *text = qobject_cast<TextResource *>(resource);
        if (text) {
            sources << text->GetText();
        }
    }

    if (sources.isEmpty()) {
        QMessageBox::information(
            this, tr("Export PGN"),
            tr("This book carries no PGN.\n\n"
               "Books built by ChessBook Studio keep their games under "
               "chess/games/ unless they were exported clean."));
        return;
    }

    const QString path = QFileDialog::getSaveFileName(
        this, tr("Export PGN"), m_LastFolderOpen, tr("Chess games (*.pgn)"));
    if (path.isEmpty()) {
        return;
    }

    // A blank line between games: that is what makes a concatenation of them a
    // PGN file rather than one game with a great many headers.
    QString combined;
    foreach (const QString &source, sources) {
        combined += source.trimmed() + QLatin1String("\n\n");
    }

    if (!BookExporter::writeWhole(path, combined.toUtf8())) {
        QMessageBox::warning(this, tr("Export PGN"),
                             tr("Could not write %1.").arg(path));
        return;
    }

    m_LastFolderOpen = QFileInfo(path).absolutePath();
    statusBar()->showMessage(
        tr("Wrote %1 game file(s) to %2.")
            .arg(sources.size()).arg(QFileInfo(path).fileName()),
        STATUS_TIMEOUT);
}


void MainWindow::ChessBuildBook()
{
    // This used to be a message telling the user where to find the plugin,
    // because building a book was believed to run for minutes and the bridge
    // is synchronous. Measured (chessbook/tools/build_benchmark.py): a
    // thousand-game book builds in 10.6 s cold and 0.74 s when the cache is
    // warm, on a book far larger than anybody writes. The premise was wrong,
    // so the menu entry does the thing instead of routing the user.
    //
    // It runs through the plugin rather than reimplementing the pipeline in
    // C++: the plugin is tested, it already writes the files back into the
    // book, and PluginRunner puts up its own window with output and a way out.
    if (!RunChessPlugin(QStringLiteral("BuildBook"))) {
        return;   // RunChessPlugin said why on the status bar
    }
    ResourcesAddedOrDeletedOrMoved();
    statusBar()->showMessage(tr("Book rebuilt from its PGN."), STATUS_TIMEOUT);
}


void MainWindow::ChessTranslateBook()
{
    // Same shape as the rebuild: the TranslateBook plugin is where the work
    // is tested -- it cuts every chapter into paragraphs, hides tags and
    // moves behind sentinels, sends the prose to the service in batches and
    // writes the answer back into the book -- and PluginRunner supplies the
    // window with the running output, the QA summary and a way out. What the
    // menu entry adds is being where the other book operations are.
    if (!RunChessPlugin(QStringLiteral("TranslateBook"))) {
        return;   // RunChessPlugin said why
    }
    ResourcesAddedOrDeletedOrMoved();
    statusBar()->showMessage(
        tr("Book translated in memory. Save it to keep the translation."),
        STATUS_TIMEOUT);
}


// --------------------------------------------------------------------------
// Saving the book as something other than an EPUB
//
// All three go through BookExporter, which assembles once and prints the
// result for the PDF -- so the HTML somebody saves and the PDF they get are
// the same document. See the note on that class.
// --------------------------------------------------------------------------

void MainWindow::ChessExportHtml()
{
    const QString path = QFileDialog::getSaveFileName(
        this, tr("Save Book as HTML"), m_LastFolderOpen,
        tr("Web page (*.html *.htm)"));
    if (path.isEmpty()) {
        return;
    }

    QApplication::setOverrideCursor(Qt::WaitCursor);
    BookExporter exporter(this);
    QString problem;
    const bool done = exporter.exportHtmlFile(m_Book.data(), path, &problem);
    QApplication::restoreOverrideCursor();

    if (!done) {
        QMessageBox::warning(this, tr("Save Book as HTML"), problem);
        return;
    }
    m_LastFolderOpen = QFileInfo(path).absolutePath();
    statusBar()->showMessage(
        tr("Saved %1. Everything is inside it -- styles and diagrams both.")
            .arg(QFileInfo(path).fileName()),
        STATUS_TIMEOUT);
}


void MainWindow::ChessExportHtmlFolder()
{
    const QString folder = QFileDialog::getExistingDirectory(
        this, tr("Choose an empty folder for the book"), m_LastFolderOpen);
    if (folder.isEmpty()) {
        return;
    }

    // Writing a tree of files into a folder somebody picked is the sort of
    // thing that overwrites a holiday. Ask when it is not empty.
    if (!QDir(folder).isEmpty()) {
        const int answer = QMessageBox::question(
            this, tr("Save Book as HTML"),
            tr("%1 is not empty.\n\nFiles with the same names will be "
               "replaced. Continue?").arg(folder),
            QMessageBox::Yes | QMessageBox::No, QMessageBox::No);
        if (answer != QMessageBox::Yes) {
            return;
        }
    }

    QApplication::setOverrideCursor(Qt::WaitCursor);
    BookExporter exporter(this);
    QString problem;
    const bool done = exporter.exportHtmlFolder(m_Book.data(), folder, &problem);
    QApplication::restoreOverrideCursor();

    if (!done) {
        QMessageBox::warning(this, tr("Save Book as HTML"), problem);
        return;
    }
    m_LastFolderOpen = folder;
    statusBar()->showMessage(
        tr("Saved into %1. Open index.html to read it.").arg(folder),
        STATUS_TIMEOUT);
}


void MainWindow::ChessExportPdf()
{
    const QString path = QFileDialog::getSaveFileName(
        this, tr("Save Book as PDF"), m_LastFolderOpen, tr("PDF (*.pdf)"));
    if (path.isEmpty()) {
        return;
    }

    // Laying out a large book takes seconds and the engine works
    // asynchronously; the wait cursor is the honest signal until this moves to
    // a progress dialog.
    QApplication::setOverrideCursor(Qt::WaitCursor);
    BookExporter exporter(this);
    QString problem;
    const bool done = exporter.exportPdf(m_Book.data(), path, &problem);
    QApplication::restoreOverrideCursor();

    if (!done) {
        QMessageBox::warning(this, tr("Save Book as PDF"), problem);
        return;
    }
    m_LastFolderOpen = QFileInfo(path).absolutePath();
    statusBar()->showMessage(
        tr("Saved %1. This is a PDF for reading and for printing at home, "
           "not for a print shop.").arg(QFileInfo(path).fileName()),
        STATUS_TIMEOUT);
}


// --------------------------------------------------------------------------
// Notation and diagrams
// --------------------------------------------------------------------------

void MainWindow::ChessSelectionToDiagram()
{
    FlowTab *tab = qobject_cast<FlowTab *>(GetCurrentContentTab());
    if (!tab) {
        statusBar()->showMessage(tr("Open an XHTML file first."), STATUS_TIMEOUT);
        return;
    }

    const QString selection = tab->GetSelectedText().trimmed();
    if (selection.isEmpty()) {
        statusBar()->showMessage(
            tr("Select a FEN and try again."), STATUS_TIMEOUT);
        return;
    }

    // Only a FEN is accepted. A run of moves would need a position to play
    // them from and the selection does not say which -- assuming the start of
    // the game would quietly produce a diagram of a different position.
    ChessRoutines routines;
    const QString reply = routines.ValidateFenInPython(selection);
    if (!ChessRoutines::ReplyIsOk(reply)) {
        QMessageBox::warning(this, tr("Convert Selection"),
                             ChessRoutines::ReplyError(reply));
        return;
    }
    // `ok` here is the FEN's, not the call's: reaching Python successfully and
    // being told the text is not a position are two different answers, and the
    // envelope only reports the first.
    const QJsonObject report =
        ChessRoutines::ReplyObject(reply).value("report").toObject();
    const QString normalised = report.value("normalized").toString();
    if (!report.value("ok").toBool(false) || normalised.isEmpty()) {
        QStringList reasons;
        for (const QJsonValue &value : report.value("issues").toArray()) {
            const QJsonObject issue = value.toObject();
            if (issue.value("severity").toString() == QLatin1String("error")) {
                reasons << issue.value("message").toString();
            }
        }
        QMessageBox::information(
            this, tr("Convert Selection"),
            tr("That selection is not a position this can read.\n\n%1")
                .arg(reasons.isEmpty()
                         ? tr("Select a FEN, or set the position up on the "
                              "board and use Insert Diagram.")
                         : reasons.join(QChar('\n'))));
        return;
    }

    m_ChessDock->setFen(normalised);
    ChessInsertDiagram();
}


void MainWindow::ChessConvertNotation()
{
    // The plugin does this today. Saying so beats a menu entry that looks
    // available and is not.
    QMessageBox::information(
        this, tr("Convert Notation"),
        tr("Use the ChessTypography plugin: Plugins > Edit > ChessTypography.\n\n"
           "It converts the notation of the selection -- piece language, "
           "figurine, castling and check symbols."));
}


void MainWindow::ChessRegenerateDiagrams()
{
    // The same pipeline: regenerating every diagram *is* a rebuild that keeps
    // the games, and the diagrams fall out of it. One implementation rather
    // than two that drift.
    if (!RunChessPlugin(QStringLiteral("BuildBook"))) {
        return;
    }
    ResourcesAddedOrDeletedOrMoved();
    statusBar()->showMessage(
        tr("Diagrams regenerated with the book's current settings."),
        STATUS_TIMEOUT);
}


// --------------------------------------------------------------------------
// The book's design
// --------------------------------------------------------------------------

void MainWindow::ChessManageFonts()
{
    ChessFontManager manager(this);
    manager.exec();
}


void MainWindow::ChessBookStyle()
{
    BookStyleDesigner designer(ChessProjectSpec(), ChessSampleGame(), this);
    if (designer.exec() != QDialog::Accepted) {
        return;
    }

    // Written back to chess/project.json, which is what a rebuild reads. The
    // book itself is not rebuilt here: that runs for minutes, and doing it
    // silently on OK would be a surprise rather than a convenience.
    // Laid over what was there: the file also holds settings the designer does
    // not show, such as player aliases and the fonts declared as licensed.
    QJsonObject spec = ChessProjectSpec();
    const QJsonObject designed = designer.spec();
    for (auto it = designed.constBegin(); it != designed.constEnd(); ++it) {
        spec.insert(it.key(), it.value());
    }
    if (!ChessWriteProjectSpec(spec)) {
        QMessageBox::warning(
            this, tr("Book Style"),
            tr("The settings could not be saved into the book."));
        return;
    }
    statusBar()->showMessage(
        tr("Saved. Run Plugins > Edit > BuildBook to rebuild with them."),
        STATUS_TIMEOUT);
}


// --------------------------------------------------------------------------
// Validation
// --------------------------------------------------------------------------

QList<ValidationResult> MainWindow::ChessCollectValidation(int *error_count)
{
    QList<ValidationResult> results;
    if (error_count) {
        *error_count = 0;
    }

    QJsonArray documents;
    QJsonArray stylesheets;
    QJsonArray files;

    FolderKeeper *folder = m_Book->GetFolderKeeper();
    foreach (Resource *resource, folder->GetResourceList()) {
        files.append(resource->GetRelativePath());

        QJsonObject entry;
        entry["bookpath"] = resource->GetRelativePath();

        HTMLResource *html = qobject_cast<HTMLResource *>(resource);
        TextResource *text = qobject_cast<TextResource *>(resource);
        if (html) {
            entry["text"] = html->GetText();
            documents.append(entry);
        } else if (resource->Type() == Resource::CSSResourceType && text) {
            entry["text"] = text->GetText();
            stylesheets.append(entry);
        }
    }

    QJsonObject request;
    request["documents"] = documents;
    request["stylesheets"] = stylesheets;
    request["files"] = files;
    request["declared_licences"] =
        ChessProjectSpec().value("fonts").toObject().value("licensed").toArray();

    QApplication::setOverrideCursor(Qt::WaitCursor);
    ChessRoutines routines;
    const QString reply = routines.ValidateBookInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    QApplication::restoreOverrideCursor();

    if (!ChessRoutines::ReplyIsOk(reply)) {
        // The core being unreachable is itself a failure to report, not a
        // clean book. An automated run must stop on it.
        if (error_count) {
            *error_count = 1;
        }
        results.append(ValidationResult(
            ValidationResult::ResType_Error, QString(), 0, -1,
            tr("The chess core could not be reached: %1")
                .arg(ChessRoutines::ReplyError(reply))));
        return results;
    }

    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    if (error_count) {
        *error_count = result.value("error_count").toInt();
    }
    foreach (const QJsonValue &value, result.value("issues").toArray()) {
        const QJsonObject issue = value.toObject();
        const QString severity = issue.value("severity").toString();

        ValidationResult::ResType type = ValidationResult::ResType_Info;
        if (severity == QLatin1String("error")) {
            type = ValidationResult::ResType_Error;
        } else if (severity == QLatin1String("warning")) {
            type = ValidationResult::ResType_Warn;
        }

        results.append(ValidationResult(type,
                                        issue.value("bookpath").toString(),
                                        issue.value("line").toInt(),
                                        -1,
                                        issue.value("message").toString()));
    }

    if (results.isEmpty()) {
        results.append(ValidationResult(ValidationResult::ResType_Info,
                                        QString(), 0, -1,
                                        tr("No problems found in the chess.")));
    }

    m_ChessValidationSummary =
        tr("%1 error(s), %2 warning(s).")
            .arg(result.value("error_count").toInt())
            .arg(result.value("warning_count").toInt());
    return results;
}


void MainWindow::ChessValidate()
{
    m_ValidationResultsView->LoadResults(ChessCollectValidation(nullptr));
    m_ValidationResultsView->show();
    m_ValidationResultsView->raise();
    statusBar()->showMessage(m_ChessValidationSummary, STATUS_TIMEOUT);
}


// --------------------------------------------------------------------------
// chess/project.json -- what the book was built with. SPEC section 10.1.
// --------------------------------------------------------------------------

static const QString PROJECT_SUFFIX = QStringLiteral("chess/project.json");


QJsonObject MainWindow::ChessProjectSpec() const
{
    foreach (Resource *resource, m_Book->GetFolderKeeper()->GetResourceList()) {
        if (!resource->GetRelativePath().endsWith(PROJECT_SUFFIX)) {
            continue;
        }
        TextResource *text = qobject_cast<TextResource *>(resource);
        if (!text) {
            continue;
        }
        const QJsonDocument doc = QJsonDocument::fromJson(text->GetText().toUtf8());
        if (doc.isObject()) {
            return doc.object();
        }
    }
    // A book that ChessBook Studio did not build, or one exported clean. An
    // empty object means "the core's defaults", which is the right answer.
    return QJsonObject();
}


bool MainWindow::ChessWriteProjectSpec(const QJsonObject &spec)
{
    const QString json = QString::fromUtf8(
        QJsonDocument(spec).toJson(QJsonDocument::Indented));

    FolderKeeper *folder = m_Book->GetFolderKeeper();
    foreach (Resource *resource, folder->GetResourceList()) {
        if (!resource->GetRelativePath().endsWith(PROJECT_SUFFIX)) {
            continue;
        }
        TextResource *text = qobject_cast<TextResource *>(resource);
        if (!text) {
            return false;
        }
        text->SetText(json);
        m_Book->SetModified();
        return true;
    }

    // No project file: the book was made some other way. Add one, so the
    // settings survive the session and a rebuild has something to read.
    const QString bookpath =
        Utility::startingDir(m_Book->GetOPF()->GetRelativePath()) +
        "/" + PROJECT_SUFFIX;
    AddLoadedTextFile(folder, json, ".json", "application/json", bookpath);
    m_Book->SetModified();
    return true;
}


QString MainWindow::ChessSampleGame() const
{
    foreach (Resource *resource, m_Book->GetFolderKeeper()->GetResourceList()) {
        if (resource->Type() != Resource::PgnResourceType) {
            continue;
        }
        TextResource *text = qobject_cast<TextResource *>(resource);
        if (text) {
            return text->GetText();
        }
    }
    return QString();
}


// --------------------------------------------------------------------------
// Synchronisation between the document and the board
// --------------------------------------------------------------------------

//: A move span as the markup contract writes it -- see chessbook/MARKUP.md.
//: The FEN is the position *after* the move, which is what makes a published
//: book readable back into a game.
static const QString FEN_ATTRIBUTE = QStringLiteral("data-fen=\"");


void MainWindow::ChessFollowCursor()
{
    if (!m_ChessDock || !m_ChessDock->isVisible() || m_ChessSyncing) {
        return;   // nothing to update, so do not pay for the scan
    }

    FlowTab *tab = qobject_cast<FlowTab *>(GetCurrentContentTab());
    if (!tab) {
        return;
    }
    const QString text = tab->GetText();
    const int position = tab->GetCursorPosition();
    if (text.isEmpty() || position < 0) {
        return;
    }

    // The nearest data-fen at or before the cursor, found by searching
    // *backwards* from the cursor and stopping at the first hit. A forward
    // sweep of the whole chapter would be correct too, but this runs on every
    // arrow key: in annotated analysis the previous move is a few hundred
    // characters back, so the search reads a fraction of the document rather
    // than all of it. That is the difference between the roadmap's 16 ms
    // budget and a visible stutter in a 500 KB chapter.
    const int start = text.lastIndexOf(FEN_ATTRIBUTE, position);
    if (start < 0) {
        return;
    }
    const int valueStart = start + FEN_ATTRIBUTE.length();
    const int valueEnd = text.indexOf(QLatin1Char('"'), valueStart);
    if (valueEnd < 0) {
        return;   // unterminated attribute: the chapter is mid-edit
    }

    // The document stores the FEN HTML-escaped; the board wants it raw.
    const QString found =
        Utility::DecodeXML(text.mid(valueStart, valueEnd - valueStart));
    if (found.isEmpty()) {
        return;
    }

    m_ChessSyncing = true;
    m_ChessDock->syncToFen(found);
    m_ChessSyncing = false;
}


void MainWindow::ChessLocateInDocument(const QString &fen)
{
    if (m_ChessSyncing) {
        return;
    }
    FlowTab *tab = qobject_cast<FlowTab *>(GetCurrentContentTab());
    if (!tab || fen.isEmpty()) {
        return;
    }
    const QString text = tab->GetText();
    // The document stores the FEN HTML-escaped, so the needle has to be too.
    const int index = text.indexOf(QString("data-fen=\"%1\"").arg(fen.toHtmlEscaped()));
    if (index < 0) {
        return;
    }
    m_ChessSyncing = true;
    tab->ScrollToPosition(index);
    m_ChessSyncing = false;
}


// --------------------------------------------------------------------------
// Automate steps
//
// The same work as the menu actions with the dialogs taken out: an automated
// run has nobody to click OK. Each reports failure so a pipeline stops where
// the chess broke instead of carrying on and publishing it.
// --------------------------------------------------------------------------

bool MainWindow::ChessValidateForAutomate()
{
    int errors = 0;
    const QList<ValidationResult> results = ChessCollectValidation(&errors);
    m_ValidationResultsView->LoadResults(results);

    // Errors stop the run; warnings do not. A warning is the book disagreeing
    // with itself in a way a person has to arbitrate -- a header result
    // against a printed one -- and stopping every nightly build on one would
    // teach everybody to take the step out.
    return errors == 0;
}


bool MainWindow::ChessRegenerateForAutomate()
{
    // Regenerating every diagram is a rebuild that keeps the games: the same
    // pipeline, the same cache, and the diagrams fall out of it. Going through
    // the plugin is what keeps it one implementation rather than two.
    return RunChessPlugin(QStringLiteral("BuildBook"));
}


bool MainWindow::ChessRebuildForAutomate()
{
    return RunChessPlugin(QStringLiteral("BuildBook"));
}


bool MainWindow::RunChessPlugin(const QString &name)
{
    PluginDB &plugins = PluginDB::instance();
    if (!plugins.all_plugins().contains(name)) {
        // The plugin folder is read at start-up. A plugin dropped into it
        // while Sigil runs -- which is how these are deployed during
        // development -- is picked up by asking again before giving up.
        plugins.load_plugins_from_disk();
    }
    if (!plugins.all_plugins().contains(name)) {
        ShowMessageOnStatusBar(tr("The %1 plugin is not installed.").arg(name));
        QMessageBox::information(
            this, tr("Plugin not installed"),
            tr("This command runs the %1 plugin, which is not installed.\n\n"
               "Install it with Edit > Preferences > Plugins > Add Plugin, "
               "choosing %1.zip from the chessbook/dist folder of ChessBook Studio.")
                .arg(name));
        return false;
    }
    PluginRunner runner(m_TabManager, this);
    runner.exec(name);
    qApp->processEvents();
    return runner.getResult() == "success";
}
