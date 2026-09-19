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

#include <QCoreApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QFormLayout>
#include <QGridLayout>
#include <QGroupBox>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QSpinBox>
#include <QVBoxLayout>

#include "Chess/BookSettingsWidget.h"
#include "EmbedPython/ChessRoutines.h"

//: The PGN tags a book is plausibly chaptered by. Anything else can be typed:
//: the field is editable, because a bespoke tag is somebody's whole filing
//: system and refusing it would send them back to a text editor.
static const char *CHAPTER_HEADERS[] = {"Event", "Site", "Round", "White",
                                        "Black", "ECO", "Date", "Annotator"};

//: Language codes to something a person recognises. Only the ones a chess
//: book is likely to be set in are named; the rest show as their code, which
//: is better than a wrong name.
struct LanguageName { const char *code; const char *name; };
static const LanguageName LANGUAGE_NAMES[] = {
    {"en", QT_TRANSLATE_NOOP("BookSettingsWidget", "English")},
    {"pt", QT_TRANSLATE_NOOP("BookSettingsWidget", "Portuguese")},
    {"es", QT_TRANSLATE_NOOP("BookSettingsWidget", "Spanish")},
    {"de", QT_TRANSLATE_NOOP("BookSettingsWidget", "German")},
    {"fr", QT_TRANSLATE_NOOP("BookSettingsWidget", "French")},
    {"it", QT_TRANSLATE_NOOP("BookSettingsWidget", "Italian")},
    {"nl", QT_TRANSLATE_NOOP("BookSettingsWidget", "Dutch")},
    {"ru", QT_TRANSLATE_NOOP("BookSettingsWidget", "Russian")},
};


static QString LanguageLabel(const QString &code)
{
    for (const LanguageName &entry : LANGUAGE_NAMES) {
        if (code == QLatin1String(entry.code)) {
            return QCoreApplication::translate("BookSettingsWidget", entry.name)
                   + QString(" (%1)").arg(code);
        }
    }
    return code;
}


static QString DiagramModeLabel(const QString &mode)
{
    if (mode == QLatin1String("svg")) {
        return QCoreApplication::translate(
            "BookSettingsWidget", "Vector images — works everywhere");
    }
    if (mode == QLatin1String("font")) {
        return QCoreApplication::translate(
            "BookSettingsWidget", "Chess font — smaller, needs the font");
    }
    if (mode == QLatin1String("font-with-svg-fallback")) {
        return QCoreApplication::translate(
            "BookSettingsWidget", "Chess font, with images as a fallback");
    }
    return mode;
}


static QString IndexLabel(const QString &kind)
{
    if (kind == QLatin1String("players"))   return QCoreApplication::translate("BookSettingsWidget", "Players");
    if (kind == QLatin1String("openings"))  return QCoreApplication::translate("BookSettingsWidget", "Openings (ECO)");
    if (kind == QLatin1String("games"))     return QCoreApplication::translate("BookSettingsWidget", "Games");
    if (kind == QLatin1String("endgames"))  return QCoreApplication::translate("BookSettingsWidget", "Endgames");
    if (kind == QLatin1String("themes"))    return QCoreApplication::translate("BookSettingsWidget", "Themes");
    if (kind == QLatin1String("positions")) return QCoreApplication::translate("BookSettingsWidget", "Positions");
    return kind;
}


BookSettingsWidget::BookSettingsWidget(QWidget *parent)
    : QWidget(parent),
      m_title(nullptr), m_author(nullptr), m_language(nullptr),
      m_template(nullptr), m_templateNote(nullptr),
      m_notation(nullptr), m_figurine(nullptr), m_figurineFont(nullptr),
      m_castling(nullptr),
      m_diagramMode(nullptr), m_diagramSize(nullptr), m_orientation(nullptr),
      m_coordinates(nullptr), m_autoEvery(nullptr), m_fontProfile(nullptr),
      m_embedFont(nullptr), m_translationMode(nullptr),
      m_chapterMode(nullptr), m_chapterHeader(nullptr), m_chapterSize(nullptr),
      m_classifyEco(nullptr), m_keepSource(nullptr),
      m_usable(false)
{
    BuildUi();
    LoadOptions();
    ConnectSignals();
    UpdateEnabledState();
}


void BookSettingsWidget::BuildUi()
{
    // -- The book ----------------------------------------------------------
    m_title = new QLineEdit(this);
    m_title->setPlaceholderText(tr("taken from the games if left empty"));
    m_author = new QLineEdit(this);
    m_language = new QComboBox(this);
    m_language->setEditable(true);
    m_language->setToolTip(tr("The language the book's prose is in"));

    QFormLayout *bookForm = new QFormLayout();
    bookForm->addRow(tr("Title:"), m_title);
    bookForm->addRow(tr("Author:"), m_author);
    bookForm->addRow(tr("Language:"), m_language);

    QGroupBox *bookBox = new QGroupBox(tr("Book"), this);
    bookBox->setLayout(bookForm);

    // -- Design ------------------------------------------------------------
    m_template = new QComboBox(this);
    m_templateNote = new QLabel(this);
    m_templateNote->setWordWrap(true);
    m_templateNote->setEnabled(false);

    QFormLayout *designForm = new QFormLayout();
    designForm->addRow(tr("Template:"), m_template);
    designForm->addRow(QString(), m_templateNote);

    QGroupBox *designBox = new QGroupBox(tr("Design"), this);
    designBox->setLayout(designForm);

    // -- Notation ----------------------------------------------------------
    m_notation = new QComboBox(this);
    m_figurine = new QCheckBox(tr("Figurine notation (♘f3 rather than Nf3)"), this);
    m_figurineFont = new QCheckBox(
        tr("Draw figurines with the chess font (Informator style)"), this);
    m_figurineFont->setToolTip(
        tr("Uses the chess font chosen under Diagrams instead of the Unicode "
           "symbols. The move still reads \"Nf3\" when the book is searched or "
           "copied — only the drawing changes."));
    m_castling = new QComboBox(this);
    m_castling->addItem(QStringLiteral("O-O"), QStringLiteral("O-O"));
    m_castling->addItem(QStringLiteral("0-0"), QStringLiteral("0-0"));

    // The font variant has no meaning without figurines to draw.
    connect(m_figurine, &QCheckBox::toggled,
            m_figurineFont, &QWidget::setEnabled);
    m_figurineFont->setEnabled(m_figurine->isChecked());

    QFormLayout *notationForm = new QFormLayout();
    notationForm->addRow(tr("Piece letters:"), m_notation);
    notationForm->addRow(QString(), m_figurine);
    notationForm->addRow(QString(), m_figurineFont);
    notationForm->addRow(tr("Castling:"), m_castling);

    QGroupBox *notationBox = new QGroupBox(tr("Notation"), this);
    notationBox->setLayout(notationForm);

    // -- Diagrams ----------------------------------------------------------
    m_diagramMode = new QComboBox(this);
    m_diagramSize = new QDoubleSpinBox(this);
    m_diagramSize->setRange(0.0, 160.0);
    m_diagramSize->setSingleStep(2.5);
    m_diagramSize->setDecimals(1);
    m_diagramSize->setSuffix(tr(" mm"));
    m_diagramSize->setSpecialValueText(tr("template default"));

    m_orientation = new QComboBox(this);
    m_orientation->addItem(tr("White at the bottom"), QStringLiteral("white"));
    m_orientation->addItem(tr("Black at the bottom"), QStringLiteral("black"));

    m_coordinates = new QCheckBox(tr("Show coordinates"), this);

    m_autoEvery = new QSpinBox(this);
    m_autoEvery->setRange(0, 200);
    m_autoEvery->setSpecialValueText(tr("only where asked"));
    m_autoEvery->setToolTip(
        tr("Add a diagram every N plies, on top of the ones the games ask for"));

    m_fontProfile = new QComboBox(this);
    m_embedFont = new QCheckBox(tr("Embed the chess font"), this);
    m_embedFont->setToolTip(
        tr("Without this, readers see the diagrams only if they happen to "
           "have the font installed"));
    m_translationMode = new QCheckBox(
        tr("Prepare for online translation (protect headers; add diagrams later)"),
        this);
    m_translationMode->setToolTip(
        tr("Creates a translator-safe EPUB without diagrams. Use Rebuild Book "
           "from PGN after translation to restore headers and generate "
           "Chess Merida diagrams."));

    QFormLayout *diagramForm = new QFormLayout();
    diagramForm->addRow(tr("Mode:"), m_diagramMode);
    diagramForm->addRow(tr("Size:"), m_diagramSize);
    diagramForm->addRow(tr("Orientation:"), m_orientation);
    diagramForm->addRow(QString(), m_coordinates);
    diagramForm->addRow(tr("Automatic every:"), m_autoEvery);
    diagramForm->addRow(tr("Chess font:"), m_fontProfile);
    diagramForm->addRow(QString(), m_embedFont);
    diagramForm->addRow(QString(), m_translationMode);

    QGroupBox *diagramBox = new QGroupBox(tr("Diagrams"), this);
    diagramBox->setLayout(diagramForm);

    // -- Chapters ----------------------------------------------------------
    m_chapterMode = new QComboBox(this);
    m_chapterMode->addItem(tr("One sequence, no chapters"), QStringLiteral("none"));
    m_chapterMode->addItem(tr("Group by a PGN tag"), QStringLiteral("header"));
    m_chapterMode->addItem(tr("Every N games"), QStringLiteral("count"));

    m_chapterHeader = new QComboBox(this);
    m_chapterHeader->setEditable(true);
    for (const char *header : CHAPTER_HEADERS) {
        m_chapterHeader->addItem(QString::fromLatin1(header));
    }

    m_chapterSize = new QSpinBox(this);
    m_chapterSize->setRange(1, 500);
    m_chapterSize->setValue(20);

    QFormLayout *chapterForm = new QFormLayout();
    chapterForm->addRow(tr("Group:"), m_chapterMode);
    chapterForm->addRow(tr("By tag:"), m_chapterHeader);
    chapterForm->addRow(tr("Games per chapter:"), m_chapterSize);

    QGroupBox *chapterBox = new QGroupBox(tr("Chapters"), this);
    chapterBox->setLayout(chapterForm);

    // -- Indexes -----------------------------------------------------------
    QGroupBox *indexBox = new QGroupBox(tr("Indexes"), this);
    indexBox->setLayout(new QGridLayout());

    // -- Source ------------------------------------------------------------
    m_classifyEco = new QComboBox(this);
    m_classifyEco->addItem(tr("Only when the game has no ECO tag"),
                           QStringLiteral("missing"));
    m_classifyEco->addItem(tr("Always, replacing the tag"),
                           QStringLiteral("always"));
    m_classifyEco->addItem(tr("Never"), QStringLiteral("never"));
    m_classifyEco->setToolTip(
        tr("A published source usually knows its own openings better than a "
           "table does, so its tag is kept unless you say otherwise"));

    m_keepSource = new QCheckBox(
        tr("Keep the PGN inside the book, so it can be rebuilt"), this);
    m_keepSource->setChecked(true);

    QFormLayout *sourceForm = new QFormLayout();
    sourceForm->addRow(tr("Derive ECO codes:"), m_classifyEco);
    sourceForm->addRow(QString(), m_keepSource);

    QGroupBox *sourceBox = new QGroupBox(tr("Source and classification"), this);
    sourceBox->setLayout(sourceForm);

    // -- Layout ------------------------------------------------------------
    QGridLayout *layout = new QGridLayout(this);
    layout->addWidget(bookBox,     0, 0);
    layout->addWidget(designBox,   1, 0);
    layout->addWidget(notationBox, 2, 0);
    layout->addWidget(diagramBox,  0, 1, 2, 1);
    layout->addWidget(chapterBox,  2, 1);
    layout->addWidget(indexBox,    3, 0);
    layout->addWidget(sourceBox,   3, 1);
    layout->setRowStretch(4, 1);

    // Filled by LoadOptions, which needs the box to exist first.
    indexBox->setObjectName(QStringLiteral("indexBox"));
}


void BookSettingsWidget::LoadOptions()
{
    ChessRoutines routines;
    const QString reply = routines.BookOptionsInPython(QStringLiteral("{}"));
    if (!ChessRoutines::ReplyIsOk(reply)) {
        // Every list stays empty and the caller can say so. Filling them with
        // guesses would offer a template the core does not have and fail at
        // build time instead of here.
        m_problem = ChessRoutines::ReplyError(reply);
        return;
    }
    const QJsonObject options = ChessRoutines::ReplyObject(reply);

    for (const QJsonValue &value : options.value("templates").toArray()) {
        const QJsonObject entry = value.toObject();
        const QString id = entry.value("id").toString();
        m_template->addItem(entry.value("display_name").toString(), id);
        m_templateInfo.insert(id, entry);
    }

    for (const QJsonValue &value : options.value("notation_languages").toArray()) {
        const QString code = value.toString();
        m_notation->addItem(LanguageLabel(code), code);
        m_language->addItem(LanguageLabel(code), code);
    }

    for (const QJsonValue &value : options.value("diagram_modes").toArray()) {
        const QString mode = value.toString();
        m_diagramMode->addItem(DiagramModeLabel(mode), mode);
    }

    for (const QJsonValue &value : options.value("font_profiles").toArray()) {
        const QString profile = value.toString();
        m_fontProfile->addItem(profile, profile);
    }

    QGroupBox *indexBox = findChild<QGroupBox *>(QStringLiteral("indexBox"));
    QGridLayout *indexLayout = qobject_cast<QGridLayout *>(indexBox->layout());
    int row = 0;
    int column = 0;
    for (const QJsonValue &value : options.value("indexes").toArray()) {
        const QString kind = value.toString();
        QCheckBox *box = new QCheckBox(IndexLabel(kind), this);
        m_indexes.insert(kind, box);
        m_indexOrder << kind;
        indexLayout->addWidget(box, row, column);
        if (++column == 2) {
            column = 0;
            ++row;
        }
    }

    m_usable = m_template->count() > 0;
    setSpec(options.value("defaults").toObject());
}


void BookSettingsWidget::ConnectSignals()
{
    const auto changed = [this]() { emit settingsChanged(); };

    connect(m_template, QOverload<int>::of(&QComboBox::currentIndexChanged),
            this, [this, changed](int) {
                const QJsonObject info =
                    m_templateInfo.value(m_template->currentData().toString());
                m_templateNote->setText(info.value("description").toString());
                changed();
            });
    connect(m_chapterMode, QOverload<int>::of(&QComboBox::currentIndexChanged),
            this, &BookSettingsWidget::UpdateEnabledState);
    connect(m_diagramMode, QOverload<int>::of(&QComboBox::currentIndexChanged),
            this, &BookSettingsWidget::UpdateEnabledState);
    connect(m_translationMode, &QCheckBox::toggled,
            this, &BookSettingsWidget::UpdateEnabledState);

    for (QComboBox *box : findChildren<QComboBox *>()) {
        connect(box, QOverload<int>::of(&QComboBox::currentIndexChanged),
                this, changed);
    }
    for (QCheckBox *box : findChildren<QCheckBox *>()) {
        connect(box, &QCheckBox::toggled, this, changed);
    }
    for (QSpinBox *box : findChildren<QSpinBox *>()) {
        connect(box, QOverload<int>::of(&QSpinBox::valueChanged), this, changed);
    }
    for (QDoubleSpinBox *box : findChildren<QDoubleSpinBox *>()) {
        connect(box, QOverload<double>::of(&QDoubleSpinBox::valueChanged),
                this, changed);
    }
    for (QLineEdit *edit : findChildren<QLineEdit *>()) {
        connect(edit, &QLineEdit::textChanged, this, changed);
    }
}


void BookSettingsWidget::UpdateEnabledState()
{
    const QString chapters = m_chapterMode->currentData().toString();
    m_chapterHeader->setEnabled(chapters == QLatin1String("header"));
    m_chapterSize->setEnabled(chapters == QLatin1String("count"));

    // The font settings only mean anything in a mode that uses a font. Leaving
    // them live in SVG mode would let an author spend time on a choice that
    // changes nothing in the output.
    const bool usesFont =
        m_diagramMode->currentData().toString().startsWith(QLatin1String("font"));
    const bool translation = m_translationMode->isChecked();
    m_diagramMode->setEnabled(!translation);
    m_diagramSize->setEnabled(!translation);
    m_orientation->setEnabled(!translation);
    m_coordinates->setEnabled(!translation);
    m_autoEvery->setEnabled(!translation);
    m_fontProfile->setEnabled(usesFont && !translation);
    m_embedFont->setEnabled(usesFont && !translation);
}


// --------------------------------------------------------------------------
// Reading and writing the spec
// --------------------------------------------------------------------------

QJsonObject BookSettingsWidget::spec() const
{
    QJsonObject spec;
    spec["title"] = m_title->text().trimmed();
    spec["author"] = m_author->text().trimmed();
    spec["language"] = m_language->currentData().isValid()
                           ? m_language->currentData().toString()
                           : m_language->currentText().trimmed();
    spec["template"] = m_template->currentData().toString();

    spec["notation_language"] = m_notation->currentData().toString();
    spec["figurine"] = m_figurine->isChecked();
    spec["figurine_font"] = m_figurine->isChecked() && m_figurineFont->isChecked();
    spec["castling"] = m_castling->currentData().toString();

    spec["diagram_mode"] = m_diagramMode->currentData().toString();
    spec["diagram_size_mm"] = m_diagramSize->value();
    spec["diagram_orientation"] = m_orientation->currentData().toString();
    spec["diagram_coordinates"] = m_coordinates->isChecked();
    spec["auto_diagram_every"] = m_autoEvery->value();
    spec["font_profile"] = m_fontProfile->currentData().toString();
    spec["embed_font"] = m_embedFont->isChecked();
    spec["translation_mode"] = m_translationMode->isChecked();

    QJsonObject chapters;
    chapters["mode"] = m_chapterMode->currentData().toString();
    chapters["header"] = m_chapterHeader->currentText().trimmed();
    chapters["size"] = m_chapterSize->value();
    spec["chapters"] = chapters;

    // In the order the core lists them, not the order the boxes were ticked:
    // the indexes appear in the book in this order and a rebuild must not
    // reshuffle them because somebody re-ticked one.
    QJsonArray indexes;
    for (const QString &kind : m_indexOrder) {
        if (m_indexes.value(kind)->isChecked()) {
            indexes.append(kind);
        }
    }
    spec["indexes"] = indexes;

    spec["classify_eco"] = m_classifyEco->currentData().toString();
    spec["keep_source"] = m_keepSource->isChecked();
    return spec;
}


void BookSettingsWidget::setSpec(const QJsonObject &spec)
{
    if (spec.contains("title")) {
        m_title->setText(spec.value("title").toString());
    }
    if (spec.contains("author")) {
        m_author->setText(spec.value("author").toString());
    }
    Select(m_language, spec.value("language").toString());
    Select(m_template, spec.value("template").toString());

    Select(m_notation, spec.value("notation_language").toString());
    if (spec.contains("figurine")) {
        m_figurine->setChecked(spec.value("figurine").toBool());
    }
    if (spec.contains("figurine_font")) {
        m_figurineFont->setChecked(spec.value("figurine_font").toBool());
    }
    m_figurineFont->setEnabled(m_figurine->isChecked());
    Select(m_castling, spec.value("castling").toString());

    Select(m_diagramMode, spec.value("diagram_mode").toString());
    if (spec.contains("diagram_size_mm")) {
        m_diagramSize->setValue(spec.value("diagram_size_mm").toDouble());
    }
    Select(m_orientation, spec.value("diagram_orientation").toString());
    if (spec.contains("diagram_coordinates")) {
        m_coordinates->setChecked(spec.value("diagram_coordinates").toBool());
    }
    if (spec.contains("auto_diagram_every")) {
        m_autoEvery->setValue(spec.value("auto_diagram_every").toInt());
    }
    Select(m_fontProfile, spec.value("font_profile").toString());
    if (spec.contains("embed_font")) {
        m_embedFont->setChecked(spec.value("embed_font").toBool());
    }
    if (spec.contains("translation_mode")) {
        m_translationMode->setChecked(spec.value("translation_mode").toBool());
    }

    const QJsonObject chapters = spec.value("chapters").toObject();
    if (!chapters.isEmpty()) {
        Select(m_chapterMode, chapters.value("mode").toString());
        const QString header = chapters.value("header").toString();
        if (!header.isEmpty()) {
            m_chapterHeader->setCurrentText(header);
        }
        if (chapters.contains("size")) {
            m_chapterSize->setValue(chapters.value("size").toInt());
        }
    }

    if (spec.contains("indexes")) {
        QStringList wanted;
        for (const QJsonValue &value : spec.value("indexes").toArray()) {
            wanted << value.toString();
        }
        for (const QString &kind : m_indexOrder) {
            m_indexes.value(kind)->setChecked(wanted.contains(kind));
        }
    }

    Select(m_classifyEco, spec.value("classify_eco").toString());
    if (spec.contains("keep_source")) {
        m_keepSource->setChecked(spec.value("keep_source").toBool());
    }

    UpdateEnabledState();
}


void BookSettingsWidget::Select(QComboBox *box, const QString &value)
{
    if (value.isEmpty()) {
        return;
    }
    const int index = box->findData(value);
    if (index >= 0) {
        box->setCurrentIndex(index);
    } else if (box->isEditable()) {
        box->setCurrentText(value);
    }
}
