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
#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFileDialog>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QSpinBox>
#include <QVBoxLayout>

#include "Chess/EngineSettings.h"
#include "EmbedPython/ChessRoutines.h"
#include "Misc/SettingsStore.h"

static const QString SETTINGS_GROUP = QStringLiteral("chessengine");


EngineSettings EngineSettings::load()
{
    EngineSettings settings;
    SettingsStore store;
    store.beginGroup(SETTINGS_GROUP);
    settings.path = store.value("path", QString()).toString();
    settings.args = store.value("args", QStringList()).toStringList();
    settings.threads = store.value("threads", 0).toInt();
    settings.hashMb = store.value("hash_mb", 0).toInt();
    settings.multipv = store.value("multipv", 3).toInt();
    settings.panelMovetimeMs = store.value("panel_movetime_ms", 300).toInt();
    settings.gameMovetimeMs = store.value("game_movetime_ms", 500).toInt();
    settings.includeVariations = store.value("include_variations", true).toBool();
    store.endGroup();
    return settings;
}


void EngineSettings::save() const
{
    SettingsStore store;
    store.beginGroup(SETTINGS_GROUP);
    store.setValue("path", path);
    store.setValue("args", args);
    store.setValue("threads", threads);
    store.setValue("hash_mb", hashMb);
    store.setValue("multipv", multipv);
    store.setValue("panel_movetime_ms", panelMovetimeMs);
    store.setValue("game_movetime_ms", gameMovetimeMs);
    store.setValue("include_variations", includeVariations);
    store.endGroup();
}


QJsonObject EngineSettings::optionsJson() const
{
    QJsonObject options;
    options["path"] = path;
    options["threads"] = threads;
    options["hash_mb"] = hashMb;
    options["multipv"] = multipv;
    if (!args.isEmpty()) {
        QJsonArray arguments;
        for (const QString &one : args) {
            arguments.append(one);
        }
        options["args"] = arguments;
    }
    return options;
}


QJsonObject EngineSettings::limitJson(int movetimeMs)
{
    QJsonObject limit;
    limit["movetime_ms"] = movetimeMs;
    return limit;
}


// --------------------------------------------------------------------------
// The dialog
// --------------------------------------------------------------------------

/**
 * The stored arguments, but only while the engine they belong to is the one
 * being asked about.
 *
 * There is no box for arguments here: almost every engine is a plain
 * executable, and a field most people must leave empty is a field most people
 * will fill in wrongly. Lc0 and its weights file are configured by editing the
 * settings file, and what this guarantees is that browsing to a different
 * binary does not silently hand it the previous one's command line.
 */
QJsonArray EngineSetupDialog::ArgumentsFor(const QString &path) const
{
    QJsonArray arguments;
    if (path.isEmpty() || path != m_settings.path) {
        return arguments;
    }
    foreach (const QString &argument, m_settings.args) {
        arguments.append(argument);
    }
    return arguments;
}


EngineSetupDialog::EngineSetupDialog(QWidget *parent)
    : QDialog(parent),
      m_settings(EngineSettings::load())
{
    setWindowTitle(tr("Chess Engine"));
    BuildUi();
    LoadEngines(false);
}


void EngineSetupDialog::BuildUi()
{
    QVBoxLayout *layout = new QVBoxLayout(this);

    QLabel *intro = new QLabel(
        tr("ChessBook Studio does not ship an engine. It uses one already "
           "installed on this computer -- Stockfish is the usual choice, and "
           "any UCI engine works."), this);
    intro->setWordWrap(true);
    layout->addWidget(intro);

    QFormLayout *form = new QFormLayout();

    m_engines = new QComboBox(this);
    m_engines->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
    connect(m_engines, SIGNAL(currentIndexChanged(int)), this, SLOT(OnEngineChosen(int)));

    QPushButton *rescan = new QPushButton(tr("Rescan"), this);
    connect(rescan, &QPushButton::clicked, this, &EngineSetupDialog::Rescan);

    QHBoxLayout *chooser = new QHBoxLayout();
    chooser->addWidget(m_engines, 1);
    chooser->addWidget(rescan);
    form->addRow(tr("Found:"), chooser);

    m_path = new QLineEdit(m_settings.path, this);
    m_path->setPlaceholderText(tr("Leave empty to use whichever engine is found"));

    QPushButton *browse = new QPushButton(tr("Browse..."), this);
    connect(browse, &QPushButton::clicked, this, &EngineSetupDialog::Browse);

    QPushButton *test = new QPushButton(tr("Test"), this);
    connect(test, &QPushButton::clicked, this, &EngineSetupDialog::Test);

    QHBoxLayout *pathRow = new QHBoxLayout();
    pathRow->addWidget(m_path, 1);
    pathRow->addWidget(browse);
    pathRow->addWidget(test);
    form->addRow(tr("Engine:"), pathRow);

    m_threads = new QSpinBox(this);
    m_threads->setRange(0, 128);
    m_threads->setSpecialValueText(tr("engine default"));
    m_threads->setValue(m_settings.threads);
    form->addRow(tr("Threads:"), m_threads);

    m_hash = new QSpinBox(this);
    m_hash->setRange(0, 32768);
    m_hash->setSingleStep(16);
    m_hash->setSuffix(tr(" MB"));
    m_hash->setSpecialValueText(tr("engine default"));
    m_hash->setValue(m_settings.hashMb);
    form->addRow(tr("Hash:"), m_hash);

    m_multipv = new QSpinBox(this);
    m_multipv->setRange(1, 8);
    m_multipv->setValue(m_settings.multipv);
    m_multipv->setToolTip(tr("How many alternative lines the chess pane shows"));
    form->addRow(tr("Lines shown:"), m_multipv);

    m_panelTime = new QSpinBox(this);
    m_panelTime->setRange(50, 5000);
    m_panelTime->setSingleStep(50);
    m_panelTime->setSuffix(tr(" ms"));
    m_panelTime->setValue(m_settings.panelMovetimeMs);
    m_panelTime->setToolTip(
        tr("Time per position while following the cursor. The pane answers "
           "between keystrokes, so this has to stay short."));
    form->addRow(tr("Time per position (pane):"), m_panelTime);

    m_gameTime = new QSpinBox(this);
    m_gameTime->setRange(50, 60000);
    m_gameTime->setSingleStep(100);
    m_gameTime->setSuffix(tr(" ms"));
    m_gameTime->setValue(m_settings.gameMovetimeMs);
    m_gameTime->setToolTip(
        tr("Time per position when analysing a whole game. That run has a "
           "progress bar and a Cancel, so it may take as long as it needs."));
    form->addRow(tr("Time per position (game):"), m_gameTime);

    m_variations = new QCheckBox(tr("Analyse variations as well as the main line"), this);
    m_variations->setChecked(m_settings.includeVariations);
    form->addRow(QString(), m_variations);

    layout->addLayout(form);

    m_status = new QLabel(this);
    m_status->setWordWrap(true);
    layout->addWidget(m_status);

    QDialogButtonBox *buttons =
        new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    connect(buttons, &QDialogButtonBox::accepted, this, &EngineSetupDialog::OnAccepted);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    layout->addWidget(buttons);
}


void EngineSetupDialog::LoadEngines(bool rescan)
{
    const QString wanted = m_path ? m_path->text().trimmed() : m_settings.path;

    QJsonObject request;
    request["path"] = wanted;
    request["args"] = ArgumentsFor(wanted);
    request["probe_all"] = true;
    request["rescan"] = rescan;

    QApplication::setOverrideCursor(Qt::WaitCursor);
    ChessRoutines routines;
    const QString reply = routines.EngineStatusInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    QApplication::restoreOverrideCursor();

    m_engines->blockSignals(true);
    m_engines->clear();
    m_engines->addItem(tr("(choose below, or leave to be found automatically)"),
                       QString());

    if (!ChessRoutines::ReplyIsOk(reply)) {
        m_status->setText(tr("The chess core could not be reached: %1")
                              .arg(ChessRoutines::ReplyError(reply)));
        m_engines->blockSignals(false);
        return;
    }

    const QJsonObject payload = ChessRoutines::ReplyObject(reply);
    int usable = 0;
    for (const QJsonValue &value : payload.value("engines").toArray()) {
        const QJsonObject entry = value.toObject();
        const QString path = entry.value("path").toString();
        const bool ok = entry.value("ok").toBool(false);
        if (ok) {
            ++usable;
        }
        // A path the user configured that does not work is listed with its
        // reason. Dropping it would leave them wondering why nothing happens.
        const QString label = ok
            ? tr("%1  --  %2").arg(entry.value("display_name").toString(), path)
            : tr("%1  --  %2 (%3)").arg(entry.value("display_name").toString(),
                                        path, entry.value("error").toString());
        m_engines->addItem(label, path);
        if (path == m_settings.path) {
            m_engines->setCurrentIndex(m_engines->count() - 1);
        }
    }
    m_engines->blockSignals(false);

    if (usable == 0) {
        m_status->setText(
            tr("No engine found. Install Stockfish, or put a UCI engine in %1.")
                .arg(payload.value("user_dir").toString()));
    } else {
        m_status->setText(tr("%n engine(s) available.", "", usable));
    }
}


QString EngineSetupDialog::CurrentPath() const
{
    const QString typed = m_path->text().trimmed();
    if (!typed.isEmpty()) {
        return typed;
    }
    return m_engines->currentData().toString();
}


void EngineSetupDialog::OnEngineChosen(int index)
{
    const QString path = m_engines->itemData(index).toString();
    if (!path.isEmpty()) {
        m_path->setText(path);
    }
}


void EngineSetupDialog::Browse()
{
#ifdef Q_OS_WIN32
    const QString filter = tr("Programs (*.exe);;All files (*)");
#else
    const QString filter = tr("All files (*)");
#endif
    const QString chosen = QFileDialog::getOpenFileName(
        this, tr("Choose a UCI engine"), m_path->text(), filter);
    if (!chosen.isEmpty()) {
        m_path->setText(chosen);
        Test();
    }
}


void EngineSetupDialog::Rescan()
{
    LoadEngines(true);
}


void EngineSetupDialog::Test()
{
    const QString path = CurrentPath();
    if (path.isEmpty()) {
        m_status->setText(tr("Choose an engine first, or leave the box empty "
                             "and one will be looked for."));
        return;
    }

    QJsonObject request;
    request["path"] = path;
    request["args"] = ArgumentsFor(path);
    request["probe_all"] = false;
    request["rescan"] = true;

    QApplication::setOverrideCursor(Qt::WaitCursor);
    ChessRoutines routines;
    const QString reply = routines.EngineStatusInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    QApplication::restoreOverrideCursor();

    if (!ChessRoutines::ReplyIsOk(reply)) {
        m_status->setText(ChessRoutines::ReplyError(reply));
        return;
    }

    const QJsonArray engines =
        ChessRoutines::ReplyObject(reply).value("engines").toArray();
    for (const QJsonValue &value : engines) {
        const QJsonObject entry = value.toObject();
        if (entry.value("source").toString() != QLatin1String("configured")) {
            continue;
        }
        if (entry.value("ok").toBool(false)) {
            m_status->setText(tr("%1 answered.").arg(entry.value("name").toString()));
        } else {
            m_status->setText(tr("That is not a working UCI engine: %1")
                                  .arg(entry.value("error").toString()));
        }
        return;
    }
    m_status->setText(tr("That path could not be checked."));
}


void EngineSetupDialog::OnAccepted()
{
    const QString chosen = CurrentPath();
    if (chosen != m_settings.path) {
        m_settings.args.clear();   // they belonged to the previous binary
    }
    m_settings.path = chosen;
    m_settings.threads = m_threads->value();
    m_settings.hashMb = m_hash->value();
    m_settings.multipv = m_multipv->value();
    m_settings.panelMovetimeMs = m_panelTime->value();
    m_settings.gameMovetimeMs = m_gameTime->value();
    m_settings.includeVariations = m_variations->isChecked();
    m_settings.save();

    // The running engine was started with the old options. Closing it here
    // means the next analysis starts the one the user just chose, rather than
    // silently going on with the previous binary until something restarts.
    ChessRoutines routines;
    routines.EngineCloseInPython();

    accept();
}
