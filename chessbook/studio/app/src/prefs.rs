//! What the user prefers: how the window and the sources look, what is done by
//! itself to a book, what the page may do, and the keys.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily, Theme, ThemePreference};
use eframe::egui::{FontId, TextStyle, vec2};
use egui_system_font_provider::SystemFontProvider;
use serde::{Deserialize, Serialize};
use studio_book::{KEPT, Kind, kept_letter};

use crate::editor::{Colours, Taste, USUAL};
use crate::keys::{self, Chosen, Keys};
use crate::lang::Words;
use crate::pages::policy;
use crate::preview::Dress;
use crate::{Studio, clipboard, fonts, ini, lang};

/// The dictionary of words that a new one is taught to, unless the user says
/// another.
pub const FIRST_LIST: &str = "default";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme: ThemePreference,
    pub interface: Face,
    pub source: Face,
    /// For a light window, and for a dark one.
    pub colours: [Colours; 2],
    pub wraps: bool,
    pub pairs_tags: bool,
    pub has_wide_cursor: bool,
    /// What the page has where the book says nothing. No name is the one of the
    /// web view.
    pub page_font: String,
    pub page_size: f32,
    /// Whether the page is dark when the window is.
    pub darkens_page: bool,
    pub has_full_paths: bool,
    pub hides_automation: bool,
    /// Whether a new book is EPUB 3.
    pub is_epub3: bool,
    pub mends_on_open: bool,
    pub mends_on_save: bool,
    /// Whether files dropped in the window are added to the book.
    pub takes_drops: bool,
    /// Whether a page may have what is on the internet, and run its scripts.
    pub is_online: bool,
    pub runs_scripts: bool,
    /// What the validator of the W3C goes by, for EPUB 2 and for EPUB 3.
    pub css_levels: [String; 2],
    /// The locale of the interface. None is the one of the system.
    pub language: String,
    /// And of the new books.
    pub book_language: String,
    /// What is written as an entity when a chapter is mended.
    pub entities: Vec<String>,
    pub spells_numbers: bool,
    /// The dictionary that also says which words are right, if any.
    pub second_dictionary: String,
    /// The lists of the user's words that are heeded, and the one a word is
    /// taught to.
    pub lists: BTreeSet<String>,
    pub first_list: String,
    pub keys: Chosen,
    /// The program that edits chapters out of this one.
    pub chapter_editor: String,
    /// The ones that opened files, by the kind of the file.
    pub programs: BTreeMap<String, Vec<PathBuf>>,
    /// How many of the texts that were copied are still known the next time.
    pub kept_copies: usize,
}

/// A font of the system, or the one the program comes with if it has no name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Face {
    pub family: String,
    pub size: f32,
    /// Where it is, and which of the file, for it not to be looked for each
    /// time the program opens.
    file: Option<(PathBuf, u32)>,
}

impl Default for Face {
    fn default() -> Face {
        Face { family: String::new(), size: USUAL_SIZE, file: None }
    }
}

const USUAL_SIZE: f32 = 13.0;

impl Default for Preferences {
    fn default() -> Preferences {
        Preferences {
            theme: ThemePreference::System,
            interface: Face::default(),
            source: Face::default(),
            colours: USUAL,
            wraps: true,
            pairs_tags: true,
            has_wide_cursor: false,
            page_font: String::new(),
            page_size: 16.0,
            darkens_page: true,
            has_full_paths: false,
            hides_automation: false,
            is_epub3: true,
            mends_on_open: false,
            mends_on_save: false,
            takes_drops: true,
            is_online: false,
            runs_scripts: false,
            css_levels: ["css21", "css3"].map(String::from),
            language: String::new(),
            book_language: String::new(),
            entities: vec![KEPT.into()],
            spells_numbers: false,
            second_dictionary: String::new(),
            lists: BTreeSet::from([FIRST_LIST.into()]),
            first_list: FIRST_LIST.into(),
            keys: Chosen::new(),
            chapter_editor: String::new(),
            programs: BTreeMap::new(),
            kept_copies: clipboard::MOST,
        }
    }
}

impl Face {
    /// Finds the file of a font that was only named.
    fn settle(&mut self) {
        let is_there = self.file.as_ref().is_some_and(|(path, _)| path.is_file());
        if self.family.is_empty() {
            self.file = None;
        } else if !is_there {
            self.file = fonts::find(&self.family);
        }
    }

    pub fn name(&mut self, family: &str) {
        if self.family != family {
            (self.family, self.file) = (family.into(), None);
        }
    }

    fn data(&self) -> Option<FontData> {
        let (path, index) = self.file.as_ref()?;
        let mut data = FontData::from_owned(std::fs::read(path).ok()?);
        data.index = *index;
        Some(data)
    }
}

fn or_of_system(locale: &str) -> String {
    if locale.is_empty() {
        sys_locale::get_locale().unwrap_or("en".into())
    } else {
        locale.to_string()
    }
}

/// How many pixels Qt makes of a point where the screen is not magnified.
const POINT: f32 = if cfg!(target_os = "macos") { 1.0 } else { 4.0 / 3.0 };

impl Preferences {
    /// The programs that opened files of this kind before.
    pub fn programs(&self, kind: Kind) -> &[PathBuf] {
        self.programs.get(&format!("{kind:?}")).map_or(&[], Vec::as_slice)
    }

    /// The language of a book that begins.
    pub fn language_of_books(&self) -> String {
        or_of_system(&self.book_language)
    }

    /// The one of the interface.
    pub fn locale(&self) -> String {
        or_of_system(&self.language)
    }

    /// What the user of Sigil chose in it, out of its settings. What Sigil has
    /// as it came stays as it comes here, for not all is alike.
    pub fn of_sigil(text: &str) -> Preferences {
        let mut new = Preferences { keys: keys::of_sigil(text), ..Preferences::default() };
        let value = |name: &str| ini::value(text, "user_preferences", name);
        let chosen = |name: &str, usual: &str| {
            value(name).filter(|value| !value.is_empty() && value != usual)
        };
        let is_on = |name: &str, usual: bool| {
            value(name).map_or(usual, |value| value == "true" || value == "1")
        };
        let size = |name: &str, usual: &str| {
            let size: f32 = chosen(name, usual)?.parse().ok()?;
            Some(size)
        };
        if let Some(family) = chosen("code_view_font_family_standard", "Courier New") {
            new.source.name(&family);
        }
        if let Some(size) = size("code_view_font_size", "10") {
            new.source.size = (size * POINT).round();
        }
        // The first is the one the system gave it.
        if let Some(font) = value("ui_font")
            && value("original_ui_font").is_some_and(|usual| usual != font)
            && let [family, size, ..] = font.split(',').collect::<Vec<_>>()[..]
        {
            new.interface.name(family);
            new.interface.size =
                size.parse().map_or(USUAL_SIZE, |size: f32| (size * POINT).round());
        }
        new.page_font = chosen("preview_font_family_standard", "Arial").unwrap_or_default();
        new.page_size = size("preview_font_size", "16").unwrap_or(new.page_size);
        new.darkens_page = is_on("preview_dark_in_dm", true);
        new.pairs_tags = is_on("code_view_highlight_open_close_tags", true);
        new.has_wide_cursor = is_on("ui_doublewidth_textcursor", false);
        new.has_full_paths = is_on("showfullpath_on", false);
        new.is_epub3 = value("default_version").is_none_or(|version| !version.starts_with('2'));
        new.is_online = is_on("remote_on", false);
        new.runs_scripts = is_on("javascript_on", false);
        for (level, name) in new
            .css_levels
            .iter_mut()
            .zip(["css_epub2_validation_spec", "css_epub3_validation_spec"])
        {
            if let Some(chosen) = value(name).filter(|it| CSS_LEVELS.iter().any(|(id, _)| id == it))
            {
                *level = chosen;
            }
        }
        new.language =
            value("ui_language").and_then(|it| lang::nearest(&it)).unwrap_or_default().into();
        new.book_language = value("default_metadata_lang").unwrap_or_default();
        if value("preserve_entity_names").is_some() {
            new.entities = ini::list(text, "preserve_entity_names");
            new.entities.retain(|entity| kept_letter(entity).is_some());
        }
        new.spells_numbers = is_on("spell_check_numbers", false);
        new.second_dictionary = value("secondary_dictionary_name").unwrap_or_default();
        if value("enabled_user_dictionaries").is_some() {
            let lists = ini::list(text, "enabled_user_dictionaries").into_iter();
            new.lists = lists.filter(|name| !name.is_empty()).collect();
        }
        if let Some(name) = value("user_dictionary_name").filter(|name| !name.is_empty()) {
            new.first_list = name;
        }
        new.chapter_editor = value("external_xhtml_editor").unwrap_or_default();
        let kept = value("clipboard_history_limit").and_then(|count| count.parse().ok());
        new.kept_copies = kept.map_or(clipboard::MOST, |kept: usize| kept.min(clipboard::MOST));
        new
    }
}

/// What the validator calls the levels, and what the user does.
pub const CSS_LEVELS: [(&str, &str); 3] =
    [("css2", "CSS Level 2"), ("css21", "CSS Level 2.1"), ("css3", "CSS Level 3")];

/// The background of a dark page and its letters.
const DARK_PAGE: [&str; 2] = ["#1e1e1e", "#dcdcdc"];

impl Studio {
    /// Has everything be as the user prefers from now on.
    pub fn adopt(&mut self, mut new: Preferences) {
        new.interface.settle();
        new.source.settle();
        if new.language != self.preferences.language {
            self.words = Words::chosen(&new.language);
        }
        self.keys = Keys::new(&new.keys);
        self.speller.heed(&new);
        self.preferences = new;
        self.adoptions += 1;
    }

    /// Takes what the user chose in the Sigil whose settings are in this folder.
    pub fn take_from_sigil(&mut self, folder: &Path) {
        let Ok(text) = std::fs::read(folder.join("sigil_v6.ini")) else { return };
        let text = String::from_utf8_lossy(&text);
        self.adopt(Preferences::of_sigil(&text));
        self.speller.is_shown =
            ini::value(&text, "user_preferences", "spell_check").is_some_and(|it| it == "true");
        let recent = ini::list(&text, "recentfiles").into_iter();
        self.recent = recent.filter(|path| !path.is_empty()).map(PathBuf::from).collect();
        self.recent.truncate(crate::RECENT);
    }

    /// Has the window look as the user prefers, once for each time that changes.
    pub(crate) fn dress(&mut self, ctx: &Context) {
        if self.dressed == self.adoptions {
            return;
        }
        self.dressed = self.adoptions;
        let Preferences { theme, interface, source, has_wide_cursor, .. } = &self.preferences;
        ctx.set_theme(*theme);
        // The keys for it are of what is being edited.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        let mut fonts = FontDefinitions::default();
        for (family, face) in
            [(FontFamily::Proportional, interface), (FontFamily::Monospace, source)]
        {
            if let Some(data) = face.data() {
                let name = format!("chosen {family}");
                fonts.font_data.insert(name.clone(), Arc::new(data));
                fonts.families.entry(family).or_default().insert(0, name);
            }
        }
        ctx.set_fonts(fonts);
        // Chinese and Japanese draw some of the same letters in other ways.
        if self.lettered != self.preferences.language {
            self.lettered = self.preferences.language.clone();
            let locale = self.preferences.locale().replace('_', "-");
            let system = SystemFontProvider::new().with_locale(Some(&locale));
            ctx.set_font_providers(vec![Arc::new(system)]);
        }
        let ratio = interface.size / USUAL_SIZE;
        ctx.all_styles_mut(|style| {
            for (name, usual) in eframe::egui::style::default_text_styles() {
                let size =
                    if name == TextStyle::Monospace { source.size } else { usual.size * ratio };
                style.text_styles.insert(name, FontId::new(size, usual.family));
            }
            let usual = eframe::egui::style::Spacing::default();
            style.spacing.interact_size = usual.interact_size * vec2(1.0, ratio);
            style.spacing.icon_width = usual.icon_width * ratio;
            style.spacing.icon_width_inner = usual.icon_width_inner * ratio;
            let usual = eframe::egui::Visuals::default().text_cursor.stroke.width;
            style.visuals.text_cursor.stroke.width =
                usual * if *has_wide_cursor { 2.0 } else { 1.0 };
        });
    }

    /// How the sources look now.
    pub(crate) fn taste(&self, theme: Theme) -> Taste {
        let Preferences { colours, wraps, pairs_tags, .. } = &self.preferences;
        let colours = colours[usize::from(theme == Theme::Dark)];
        Taste { colours, wraps: *wraps, pairs_tags: *pairs_tags }
    }

    /// Has the page look and behave as the user prefers.
    pub(crate) fn dress_page(&mut self, theme: Theme) {
        let own = &self.preferences;
        let is_dark = theme == Theme::Dark && own.darkens_page;
        if self.preview.worn == Some((self.adoptions, is_dark)) {
            return;
        }
        let mut style = format!("font-size:{}px;", own.page_size);
        if !own.page_font.is_empty() {
            style += &format!("font-family:\"{}\";", own.page_font.replace(['"', '\\'], ""));
        }
        if is_dark {
            let [back, letters] = DARK_PAGE;
            style += &format!("color-scheme:dark;background:{back};color:{letters};");
        }
        // Whatever the book says goes before it.
        let dress = Dress {
            // Paper is white.
            style: format!(
                ":where(html){{{style}}}@media print{{:where(html){{color-scheme:light;\
                 background:white;color:black}}}}"
            ),
            keys: self.keys.of_page(),
            policy: policy(own.is_online, own.runs_scripts),
            is_dark,
            sheet: self.page_style.checked_sub(1).map_or(String::new(), |place| {
                self.page_sheets()
                    .into_iter()
                    .nth(place)
                    .map(|(_, sheet)| sheet)
                    .unwrap_or_default()
            }),
        };
        self.preview.wear(dress, (self.adoptions, is_dark));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_chosen_in_sigil_comes_and_what_was_not_stays() {
        let text = "[user_preferences]\noriginal_ui_font=\"Segoe UI,9,-1,5\"\n\
            ui_font=\"Nada Sans,12,-1,5\"\ncode_view_font_family_standard=Courier New\n\
            code_view_font_size=14\npreview_font_family_standard=Arial\npreview_font_size=18\n\
            default_version=2.0\ndefault_metadata_lang=pt-BR\nui_language=pt-BR\n\
            showfullpath_on=1\nremote_on=1\njavascript_on=0\ncss_epub2_validation_spec=css2\n\
            css_epub3_validation_spec=nada\nclean_on=3\nspell_check_numbers=true\n\
            code_view_highlight_open_close_tags=false\n\
            external_xhtml_editor=C:/PageEdit/PageEdit.exe\nclipboard_history_limit=99\n\
            preserve_entity_names=&#160;, &mdash;, &amp;\n\
            enabled_user_dictionaries=xadrez, default\nuser_dictionary_name=xadrez\n\
            [shortcuts]\n1\\id=MainWindow.CasingTitlecase\n1\\keySequence=Ctrl+L\nsize=1\n";
        let own = Preferences::of_sigil(text);
        assert_eq!((own.interface.family.as_str(), own.source.family.as_str()), ("Nada Sans", ""));
        assert_eq!(own.source.size, (14.0 * POINT).round());
        assert_eq!((own.page_font.as_str(), own.page_size), ("", 18.0));
        assert!(!own.is_epub3 && own.has_full_paths && own.is_online && !own.runs_scripts);
        assert!(!own.pairs_tags && own.spells_numbers && !own.mends_on_open);
        assert_eq!(own.css_levels, ["css2", "css3"]);
        assert_eq!((own.language.as_str(), own.book_language.as_str()), ("pt_BR", "pt-BR"));
        assert_eq!(own.entities, ["&#160;", "&mdash;"]);
        assert_eq!(own.lists.iter().collect::<Vec<_>>(), ["default", "xadrez"]);
        assert_eq!(own.first_list, "xadrez");
        assert_eq!(
            (own.chapter_editor.as_str(), own.kept_copies),
            ("C:/PageEdit/PageEdit.exe", 20)
        );
        assert_eq!(own.keys.get("Titlecase").map(String::as_str), Some("Ctrl+L"));
        assert_eq!(Preferences::of_sigil(""), Preferences::default());
    }
}
