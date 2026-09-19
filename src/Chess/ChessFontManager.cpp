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
#include <QDesktopServices>
#include <QDialogButtonBox>
#include <QDir>
#include <QHBoxLayout>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QListWidget>
#include <QPushButton>
#include <QSplitter>
#include <QTextBrowser>
#include <QUrl>
#include <QVBoxLayout>

#include "Chess/ChessFontManager.h"
#include "EmbedPython/ChessRoutines.h"

//: The profile identifier, on the row.
static const int ProfileIndexRole = Qt::UserRole + 1;

//: A position with a piece of every kind on both colours of square, which is
//: what makes a wrong square map visible: the starting array only exercises
//: half the mapping.
static const char *SAMPLE_FEN =
    "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 0 1";


ChessFontManager::ChessFontManager(QWidget *parent)
    : QDialog(parent),
      m_list(nullptr), m_summary(nullptr), m_licence(nullptr),
      m_sample(nullptr), m_status(nullptr), m_openFolder(nullptr)
{
    setWindowTitle(tr("Chess Fonts"));
    resize(880, 560);
    BuildUi();
    Refresh();
}


void ChessFontManager::BuildUi()
{
    m_list = new QListWidget(this);
    m_list->setAlternatingRowColors(true);

    m_summary = new QLabel(this);
    m_summary->setWordWrap(true);
    m_summary->setTextFormat(Qt::PlainText);

    m_licence = new QLabel(this);
    m_licence->setWordWrap(true);
    m_licence->setTextFormat(Qt::PlainText);

    m_sample = new QTextBrowser(this);
    m_sample->setOpenLinks(false);

    m_status = new QLabel(this);
    m_status->setWordWrap(true);

    QWidget *right = new QWidget(this);
    QVBoxLayout *rightLayout = new QVBoxLayout(right);
    rightLayout->setContentsMargins(0, 0, 0, 0);
    rightLayout->addWidget(m_summary);
    rightLayout->addWidget(m_licence);
    rightLayout->addWidget(m_sample, 1);
    rightLayout->addWidget(m_status);

    QSplitter *splitter = new QSplitter(Qt::Horizontal, this);
    splitter->addWidget(m_list);
    splitter->addWidget(right);
    splitter->setStretchFactor(0, 1);
    splitter->setStretchFactor(1, 2);

    QPushButton *refresh = new QPushButton(tr("Refresh"), this);
    m_openFolder = new QPushButton(tr("Open Profile Folder"), this);
    m_openFolder->setToolTip(
        tr("Where profiles you add yourself are kept. Generate one with "
           "chessbook/tools/derive_font_profile.py."));

    QDialogButtonBox *buttons = new QDialogButtonBox(QDialogButtonBox::Close, this);
    buttons->addButton(refresh, QDialogButtonBox::ActionRole);
    buttons->addButton(m_openFolder, QDialogButtonBox::ActionRole);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::accept);

    QVBoxLayout *layout = new QVBoxLayout(this);
    layout->addWidget(splitter, 1);
    layout->addWidget(buttons);

    connect(m_list, &QListWidget::currentRowChanged,
            this, &ChessFontManager::SelectionChanged);
    connect(refresh, &QPushButton::clicked, this, &ChessFontManager::Refresh);
    connect(m_openFolder, &QPushButton::clicked,
            this, &ChessFontManager::OpenProfileFolder);
}


void ChessFontManager::Refresh()
{
    m_list->clear();
    m_profiles = QJsonArray();

    QApplication::setOverrideCursor(Qt::WaitCursor);
    ChessRoutines routines;
    // Reading every installed font's name table takes a moment on a machine
    // with a lot of them, which is why this is a button and not a timer.
    const QString reply = routines.FontProfilesInPython(QStringLiteral("{}"));
    QApplication::restoreOverrideCursor();

    if (!ChessRoutines::ReplyIsOk(reply)) {
        m_summary->setText(ChessRoutines::ReplyError(reply));
        m_openFolder->setEnabled(false);
        return;
    }

    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    m_profiles = result.value("profiles").toArray();
    m_userDir = result.value("user_dir").toString();
    m_openFolder->setEnabled(!m_userDir.isEmpty());

    for (int index = 0; index < m_profiles.size(); ++index) {
        const QJsonObject profile = m_profiles.at(index).toObject();
        const QString name = profile.value("display_name").toString().isEmpty()
                                 ? profile.value("id").toString()
                                 : profile.value("display_name").toString();

        QListWidgetItem *item = new QListWidgetItem(name, m_list);
        item->setData(ProfileIndexRole, index);

        // A profile whose font is not on this machine will render as letters.
        // Saying so in the list is the point of the list.
        if (profile.contains("error")) {
            item->setText(tr("%1 — will not load").arg(name));
            item->setForeground(QBrush(QColor(0xC0, 0x39, 0x2B)));
        } else if (!profile.value("installed").toBool(false)) {
            item->setText(tr("%1 — font not installed").arg(name));
            item->setForeground(QBrush(QColor(0x9A, 0x6A, 0x00)));
        }
    }

    if (m_list->count() > 0) {
        m_list->setCurrentRow(0);
    } else {
        m_summary->setText(tr("No chess font profiles were found."));
    }
}


void ChessFontManager::SelectionChanged()
{
    QListWidgetItem *item = m_list->currentItem();
    if (!item) {
        return;
    }
    const int index = item->data(ProfileIndexRole).toInt();
    if (index < 0 || index >= m_profiles.size()) {
        return;
    }
    const QJsonObject profile = m_profiles.at(index).toObject();

    if (profile.contains("error")) {
        m_summary->setText(profile.value("id").toString());
        m_licence->setText(profile.value("error").toString());
        m_sample->setHtml(QString());
        m_status->setText(tr("This profile cannot be loaded, so it cannot be used."));
        return;
    }

    QStringList facts;
    facts << tr("Family: %1").arg(profile.value("family").toString());
    facts << (profile.value("installed").toBool(false)
                  ? tr("Installed on this machine")
                  : tr("NOT installed on this machine — diagrams in this font "
                       "will show as letters here and for any reader who also "
                       "lacks it"));
    if (profile.value("symbol_encoded").toBool(false)) {
        // Worth stating: it is the reason a font that "does not work" often
        // does work, once the profile knows to address it at U+F020.
        facts << tr("Symbol-encoded (glyphs at U+F0xx rather than ASCII)");
    }
    if (profile.value("user").toBool(false)) {
        facts << tr("Your own profile: %1").arg(profile.value("path").toString());
    }
    m_summary->setText(facts.join(QChar('\n')));

    const QString licence = profile.value("license").toString();
    m_licence->setText(
        licence.isEmpty()
            //: The profile records nothing about the licence. That is a fact
            //: about the profile, not a claim about the font, and it is what
            //: an author needs to know before embedding it.
            ? tr("Licence: not recorded. Confirm with the font's author "
                 "before embedding it in a published book.")
            : tr("Licence: %1").arg(licence));

    ShowSample(profile);
}


void ChessFontManager::ShowSample(const QJsonObject &profile)
{
    QJsonObject request;
    request["fen"] = QString::fromLatin1(SAMPLE_FEN);
    request["profile"] = profile.value("id").toString();

    ChessRoutines routines;
    const QString reply = routines.FontSampleInPython(
        QString::fromUtf8(QJsonDocument(request).toJson(QJsonDocument::Compact)));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        m_sample->setHtml(QString());
        m_status->setText(ChessRoutines::ReplyError(reply));
        return;
    }

    const QJsonObject result = ChessRoutines::ReplyObject(reply);
    m_sample->document()->setDefaultStyleSheet(result.value("css").toString());
    m_sample->setHtml(result.value("xhtml").toString());

    m_status->setText(
        profile.value("installed").toBool(false)
            ? tr("This is the real renderer, not a picture of one: a profile "
                 "whose square map is wrong looks wrong here.")
            : tr("The font is missing, so this shows what a reader without it "
                 "would see."));
}


void ChessFontManager::OpenProfileFolder()
{
    if (m_userDir.isEmpty()) {
        return;
    }
    // Created on the way: the folder does not exist until somebody puts a
    // profile in it, and opening a folder that is not there does nothing at
    // all, which reads as a broken button.
    QDir().mkpath(m_userDir);
    QDesktopServices::openUrl(QUrl::fromLocalFile(m_userDir));
}


QString ChessFontManager::selectedProfile() const
{
    QListWidgetItem *item = m_list->currentItem();
    if (!item) {
        return QString();
    }
    const int index = item->data(ProfileIndexRole).toInt();
    if (index < 0 || index >= m_profiles.size()) {
        return QString();
    }
    return m_profiles.at(index).toObject().value("id").toString();
}
