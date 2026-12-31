//! The spelling of the book: the dictionaries there are, the words the user
//! taught the program, and what is said of the words of a chapter.
//!
//! The dictionaries and the words are the ones of Sigil, in its own folder, so
//! that both programs know the same.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use eframe::egui::{Context, Key, Ui};
use studio_book::{Book, Kind, Lexicon, Packed, packed_lexicons, words};

use crate::automate::Automation;
use crate::dialogs::{Opened, Spelling};
use crate::editor::Cursor;
use crate::open::Open;
use crate::plugins::Plugins;
use crate::prefs::Preferences;
use crate::saved::Shelves;
use crate::{CTRL_ALT, Command, Entry, Studio, checkpoints, entry, plain};

macro_rules! shipped {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../../../../src/Resource_Files/dictionaries/", $name, ".aff")),
            include_bytes!(concat!("../../../../src/Resource_Files/dictionaries/", $name, ".dic")),
        )
    };
}

/// The dictionaries that come with the program: the rules and the words.
const SHIPPED: [(&str, &[u8], &[u8]); 5] =
    [shipped!("de_DE"), shipped!("en_GB"), shipped!("en_US"), shipped!("es"), shipped!("fr")];

/// Where the user's own dictionaries are, and their words.
const LEXICONS: &str = "hunspell_dictionaries";
pub const LISTS: &str = "user_dictionaries";

#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    Editor,
    Next,
    Learn,
    Ignore,
    Forget,
}

/// The keys are Sigil's.
pub const SPELLING: [Entry; 5] = [
    entry("Spellcheck...", Command::Spell(Act::Editor), CTRL_ALT, Key::Q),
    entry(
        "Next Misspelled Word",
        Command::Spell(Act::Next),
        eframe::egui::Modifiers::NONE,
        Key::F4,
    ),
    plain("Add Misspelled Word", Command::Spell(Act::Learn)),
    plain("Ignore Misspelled Word", Command::Spell(Act::Ignore)),
    plain("Clear Ignored Words", Command::Spell(Act::Forget)),
];

pub struct Speller {
    folder: PathBuf,
    /// By name, such as `en_US`, each read when it is first needed.
    lexicons: BTreeMap<String, OnceCell<Option<Lexicon>>>,
    /// The words of every list the user has heeded.
    learnt: BTreeSet<String>,
    /// The one a word is taught to.
    first_list: String,
    /// The dictionary that says of every language which words are right.
    second: String,
    has_digits: bool,
    ignored: HashSet<String>,
    /// What was found of the words of each language.
    found: RefCell<HashMap<String, HashMap<String, bool>>>,
    revision: u64,
    /// Whether the wrong words are marked in the source.
    pub is_shown: bool,
    /// What was offered for the last word there was a menu for.
    offered: Option<(String, Vec<String>)>,
}

impl Default for Speller {
    fn default() -> Speller {
        Speller::new(folder())
    }
}

/// Where Sigil keeps what is the user's.
pub fn folder() -> PathBuf {
    let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(folder) = variable("SIGIL_PREFS_DIR") {
        return folder.into();
    }
    let home = || PathBuf::from(variable("HOME").unwrap_or_default());
    let data = if cfg!(windows) {
        variable("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default()
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support")
    } else {
        variable("XDG_DATA_HOME").map_or_else(|| home().join(".local/share"), PathBuf::from)
    };
    data.join("sigil-ebook/sigil")
}

/// The words of one of the user's lists.
pub fn read_list(folder: &Path, name: &str) -> Vec<String> {
    let words = std::fs::read(folder.join(LISTS).join(name)).unwrap_or_default();
    let words = String::from_utf8_lossy(&words);
    let words = words.lines().map(str::trim).filter(|word| !word.is_empty());
    words.map(str::to_string).collect()
}

/// `pt_BR` and `pt-br` are the same language.
fn tag(language: &str) -> String {
    language.replace('_', "-").to_lowercase()
}

fn primary(tag: &str) -> &str {
    tag.split('-').next().unwrap_or(tag)
}

impl Speller {
    /// The one of a folder, where there may be dictionaries and words.
    pub fn new(folder: PathBuf) -> Speller {
        let mut speller = Speller {
            learnt: BTreeSet::new(),
            first_list: String::new(),
            second: String::new(),
            has_digits: false,
            folder,
            lexicons: BTreeMap::new(),
            ignored: HashSet::new(),
            found: RefCell::default(),
            revision: 0,
            is_shown: false,
            offered: None,
        };
        speller.look();
        speller.heed(&Preferences::default());
        speller
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The names of the dictionaries there are.
    pub fn names(&self) -> Vec<String> {
        self.lexicons.keys().cloned().collect()
    }

    /// Goes by what the user prefers from now on.
    pub fn heed(&mut self, own: &Preferences) {
        let lists = own.lists.iter().chain([&own.first_list]);
        self.learnt = lists.flat_map(|name| read_list(&self.folder, name)).collect();
        self.first_list.clone_from(&own.first_list);
        self.second.clone_from(&own.second_dictionary);
        self.has_digits = own.spells_numbers;
        self.change();
    }

    /// Sees which dictionaries there are.
    fn look(&mut self) {
        let files = std::fs::read_dir(self.folder.join(LEXICONS)).into_iter().flatten().flatten();
        let own = files.filter_map(|file| {
            let path = file.path();
            let is_whole = path.extension()? == "dic" && path.with_extension("aff").is_file();
            is_whole.then(|| path.file_stem()?.to_str().map(str::to_string))?
        });
        let shipped = SHIPPED.iter().map(|(name, ..)| (*name).to_string());
        self.lexicons = own.chain(shipped).map(|name| (name, OnceCell::new())).collect();
        self.change();
    }

    /// What is said of the words may be another from now on.
    fn change(&mut self) {
        self.found.borrow_mut().clear();
        self.offered = None;
        self.revision += 1;
    }

    /// Changes with what is said of the words.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The name of the dictionary of a language: its own, or else the one of
    /// another country.
    fn name(&self, language: &str) -> Option<&str> {
        let wanted = tag(language);
        let names = || self.lexicons.keys().map(String::as_str);
        let alike = || names().filter(|name| primary(&tag(name)) == primary(&wanted));
        names()
            .find(|name| tag(name) == wanted)
            .or_else(|| {
                let here = tag(&sys_locale::get_locale().unwrap_or_default());
                alike().find(|name| tag(name) == here)
            })
            .or_else(|| alike().next_back())
    }

    fn lexicon(&self, language: &str) -> Option<&Lexicon> {
        let name = self.name(language)?;
        self.lexicons[name].get_or_init(|| self.read(name)).as_ref()
    }

    /// One of the user's goes before the one that comes with the program.
    fn read(&self, name: &str) -> Option<Lexicon> {
        let path = self.folder.join(LEXICONS).join(name);
        let file =
            |extension: &str| std::fs::read(path.with_file_name(format!("{name}{extension}")));
        if let (Ok(rules), Ok(words)) = (file(".aff"), file(".dic")) {
            let mut lexicon = Lexicon::new(&rules, &words).ok()?;
            let more = file(".dic_delta").unwrap_or_default();
            lexicon.add(String::from_utf8_lossy(&more).lines());
            return Some(lexicon);
        }
        let (_, rules, words) = SHIPPED.iter().find(|(shipped, ..)| *shipped == name)?;
        Lexicon::new(rules, words).ok()
    }

    /// Whether there is a way to know how a language is spelled.
    pub fn knows(&self, language: &str) -> bool {
        self.lexicon(language).is_some()
    }

    /// Whether a word is well. One of a language nobody knows is.
    pub fn is_right(&self, word: &str, language: &str) -> bool {
        if let Some(found) = self.found.borrow().get(language).and_then(|words| words.get(word)) {
            return *found;
        }
        let is_right = self.lexicon(language).is_none_or(|lexicon| lexicon.has(word))
            || self.is_right_in_second(word)
            || self.ignored.contains(word)
            || self.has_learnt(word);
        let mut found = self.found.borrow_mut();
        let words = found.entry(language.to_string()).or_default();
        words.insert(word.to_string(), is_right);
        is_right
    }

    fn is_right_in_second(&self, word: &str) -> bool {
        let Some(lexicon) = self.lexicons.get(&self.second) else { return false };
        let lexicon = lexicon.get_or_init(|| self.read(&self.second));
        lexicon.as_ref().is_some_and(|lexicon| lexicon.has(word))
    }

    /// A word taught in small letters is also known at the start of a sentence
    /// and in a title.
    fn has_learnt(&self, word: &str) -> bool {
        if self.learnt.contains(word) {
            return true;
        }
        let small = word.to_lowercase();
        let is_shouted = word == word.to_uppercase();
        let mut others = word.chars().skip(1);
        (is_shouted || others.all(|letter| !letter.is_uppercase())) && self.learnt.contains(&small)
    }

    /// Every word of a chapter, with its language.
    pub fn words<'a>(&'a self, text: &'a str, language: &'a str) -> Vec<studio_book::Spelled<'a>> {
        words(text, language, self.has_digits, |language| {
            self.lexicon(language).map_or("", Lexicon::joints)
        })
    }

    /// Where the words that are wrong are.
    pub fn wrong(&self, text: &str, language: &str) -> Vec<Range<usize>> {
        let words = self.words(text, language).into_iter();
        let wrong = words.filter(|word| !self.is_right(&text[word.range.clone()], word.language));
        wrong.map(|word| word.range).collect()
    }

    pub fn suggest(&self, word: &str, language: &str) -> Vec<String> {
        self.lexicon(language).map(|lexicon| lexicon.suggest(word)).unwrap_or_default()
    }

    /// Takes a word as right until the program closes.
    pub fn ignore(&mut self, word: &str) {
        self.ignored.insert(word.to_string());
        self.change();
    }

    fn forget(&mut self) {
        self.ignored.clear();
        self.change();
    }

    /// Takes a word as right from now on.
    pub fn learn(&mut self, word: &str) -> Result<(), String> {
        if !self.learnt.insert(word.to_string()) {
            return Ok(());
        }
        self.change();
        let path = self.folder.join(LISTS).join(&self.first_list);
        let explain = |error: std::io::Error| format!("{}: {error}", path.display());
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(explain)?;
        }
        // Sigil may have written words there since.
        let mut text = match std::fs::read(&path) {
            Ok(data) => data,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(explain(error)),
        };
        if text.last().is_some_and(|last| *last != b'\n') {
            text.push(b'\n');
        }
        text.extend_from_slice(format!("{word}\n").as_bytes());
        std::fs::write(&path, text).map_err(explain)
    }

    /// Adds the dictionary in a file: the words, with the rules beside them, or
    /// a package with both. Gives the names of the ones added.
    pub fn add(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let explain = |path: &Path, error: String| format!("{}: {error}", path.display());
        let read =
            |path: &Path| std::fs::read(path).map_err(|error| explain(path, error.to_string()));
        let is_words = path.extension().is_some_and(|it| it.eq_ignore_ascii_case("dic"));
        let new = if is_words {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            vec![Packed { name, rules: read(&path.with_extension("aff"))?, words: read(path)? }]
        } else {
            packed_lexicons(&read(path)?).map_err(|error| explain(path, error))?
        };
        for Packed { name, rules, words } in &new {
            Lexicon::new(rules, words).map_err(|error| explain(Path::new(name), error))?;
        }
        let folder = self.folder.join(LEXICONS);
        std::fs::create_dir_all(&folder).map_err(|error| explain(&folder, error.to_string()))?;
        for Packed { name, rules, words } in &new {
            for (extension, data) in [("aff", rules), ("dic", words)] {
                let path = folder.join(format!("{name}.{extension}"));
                std::fs::write(&path, data).map_err(|error| explain(&path, error.to_string()))?;
            }
        }
        self.look();
        Ok(new.into_iter().map(|packed| packed.name).collect())
    }
}

/// What the user chose in the menu of a word.
pub enum Answer {
    Respell(String),
    Learn,
    Ignore,
}

impl Speller {
    /// The entries for the wrong word at `at` in a chapter, if there is one,
    /// and what is chosen of them with the word itself.
    pub fn menu(
        &mut self,
        ui: &mut Ui,
        words: &crate::lang::Words,
        text: &str,
        language: &str,
        at: usize,
    ) -> Option<(Range<usize>, Answer)> {
        let (range, language) = self.at(text, language, at)?;
        let word = &text[range.clone()];
        let key = format!("{language}: {word}");
        if self.offered.as_ref().is_none_or(|(offered, _)| *offered != key) {
            self.offered = Some((key, self.suggest(word, &language)));
        }
        let mut chosen = None;
        for suggestion in self.offered.iter().flat_map(|(_, suggestions)| suggestions) {
            if ui.button(suggestion).clicked() {
                chosen = Some(Answer::Respell(suggestion.clone()));
            }
        }
        ui.separator();
        for (label, answer) in
            [("Add To Default Dictionary", Answer::Learn), ("Ignore", Answer::Ignore)]
        {
            if ui.button(words.get(label)).clicked() {
                chosen = Some(answer);
            }
        }
        ui.separator();
        if chosen.is_some() {
            ui.close();
        }
        chosen.map(|answer| (range, answer))
    }

    /// The wrong word at `at`, with its language.
    fn at(&self, text: &str, language: &str, at: usize) -> Option<(Range<usize>, String)> {
        let words = self.words(text, language).into_iter();
        let mut here = words.filter(|word| word.range.start <= at && at <= word.range.end);
        let word = here.find(|word| !self.is_right(&text[word.range.clone()], word.language))?;
        Some((word.range, word.language.to_string()))
    }
}

/// The language of what does not say its own.
pub fn language(book: &Book) -> String {
    let said = book.package().language.clone();
    if said.is_empty() { sys_locale::get_locale().unwrap_or_default() } else { said }
}

/// Whether something can be done now.
pub fn can(open: &Open, act: Act) -> bool {
    let is_chapter = |path: &str| open.book.kind(path) == Kind::Chapter;
    match act {
        Act::Learn | Act::Ignore => open.active_path().is_some_and(is_chapter),
        _ => true,
    }
}

impl Studio {
    /// Has the dictionaries, the words, the clips, the searches and the
    /// checkpoints of the user be in this folder, and the plugins and the
    /// automation lists.
    pub fn set_user_folder(&mut self, folder: &Path) {
        self.speller = Speller::new(folder.to_path_buf());
        self.speller.heed(&self.preferences);
        self.saved = Shelves::new(folder);
        self.checkpoints = checkpoints::folder(folder);
        self.plugins = Plugins::new(folder);
        self.automation = Automation::new(folder);
        self.chess.set_home(folder);
    }

    pub(crate) fn spell(&mut self, ctx: &Context, act: Act) {
        self.settle(ctx);
        let Some(open) = &mut self.open else { return };
        if !can(open, act) {
            return;
        }
        match act {
            Act::Editor => {
                let dialog = Spelling::new(&self.speller, &open.book, self.shows_every_word);
                self.dialog = Some(Opened::new(dialog));
            }
            Act::Next => self.next_wrong(ctx),
            Act::Learn | Act::Ignore => {
                let language = language(&open.book);
                let Some(editor) = open.editor() else { return };
                let (text, at) = (editor.text(), editor.cursor().head);
                let Some((range, _)) = self.speller.at(text, &language, at) else {
                    return self.say("The cursor is not in a misspelled word.");
                };
                let word = text[range].to_string();
                self.settle_word(&word, act == Act::Learn);
            }
            Act::Forget => {
                self.speller.forget();
                self.status.clear();
            }
        }
    }

    /// Takes a word as right, for good or until the program closes.
    pub(crate) fn settle_word(&mut self, word: &str, is_learnt: bool) {
        if !is_learnt {
            self.speller.ignore(word);
            return self.say("Ignored word(s).");
        }
        match self.speller.learn(word) {
            Ok(()) => self.say("Added word(s) to dictionary."),
            Err(reason) => self.status = reason,
        }
    }

    /// Goes to the next wrong word of the book, from the cursor on.
    fn next_wrong(&mut self, ctx: &Context) {
        let Some(open) = &mut self.open else { return };
        let language = language(&open.book);
        let chapters = open.book.all_chapters();
        let here = chapters.iter().position(|path| open.active_path() == Some(path));
        let from = open.editor().map_or(0, |editor| editor.cursor().range().end);
        let count = chapters.len();
        // The chapter of the cursor comes again at the end, for what is before.
        let steps = (0..count + usize::from(here.is_some())).map(|step| {
            let place = here.unwrap_or(0) + step;
            (place % count, place >= count, if step == 0 && here.is_some() { from } else { 0 })
        });
        let found = steps.into_iter().find_map(|(place, again, from)| {
            let path = &chapters[place];
            let wrong = self.speller.wrong(&open.book.text(path)?, &language);
            Some((path, again, wrong.into_iter().find(|word| word.start >= from)?))
        });
        let Some((path, again, word)) = found else {
            let missing = self.speller.missing(&open.book);
            self.status = self.words.get("No misspelled words found.").to_string();
            if !missing.is_empty() {
                let missing = self.words.with("No dictionary for: %1", &missing.join(", "));
                self.status = format!("{} {missing}", self.status);
            }
            return;
        };
        open.show_file(ctx, path);
        if let Some(editor) = open.editor() {
            editor.go(Cursor { anchor: word.start, head: word.end });
            let id = editor.id();
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        self.status.clear();
        if again {
            self.say("The search began again.");
        }
    }
}

impl Speller {
    /// The languages of the book that there is no dictionary for.
    pub fn missing(&self, book: &Book) -> Vec<String> {
        let language = language(book);
        let mut found = BTreeSet::new();
        for path in book.all_chapters() {
            let text = book.text(&path).unwrap_or_default();
            for word in self.words(&text, &language) {
                if !found.contains(word.language) {
                    found.insert(word.language.to_string());
                }
            }
        }
        found.retain(|language| !self.knows(language));
        found.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::FIRST_LIST;

    /// A folder that goes away with the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path =
                std::env::temp_dir().join(format!("studio-spell-{}-{name}", std::process::id()));
            std::fs::create_dir_all(path.join(LEXICONS)).unwrap();
            Folder(path)
        }

        fn add(&self, name: &str, words: &str) {
            let path = self.0.join(LEXICONS).join(name);
            std::fs::write(path.with_extension("aff"), "SET UTF-8\n").unwrap();
            std::fs::write(path.with_extension("dic"), words).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_dictionaries_that_come_with_the_program_can_be_read() {
        let speller = Speller::new(PathBuf::from("nada"));
        for (language, right, wrong) in [
            ("en", "color", "colour"),
            ("en-GB", "colour", "colr"),
            ("es-ES", "caballo", "cabalo"),
            ("fr", "l\u{2019}échiquier", "echiquie"),
            ("de", "Springer", "Sprimger"),
        ] {
            assert!(speller.is_right(right, language), "{language} {right}");
            assert!(!speller.is_right(wrong, language), "{language} {wrong}");
            assert!(!speller.suggest(wrong, language).is_empty(), "{language}");
        }
        assert!(!speller.knows("ja"));
        assert!(speller.is_right("xyzxyz", "ja"));
    }

    #[test]
    fn a_dictionary_of_the_user_goes_before_and_serves_its_language() {
        let folder = Folder::new("proprio");
        folder.add("pt_BR", "1\npeão\n");
        folder.add("en_US", "1\ncolour\n");
        let speller = Speller::new(folder.0.clone());
        assert!(speller.is_right("colour", "en-us") && !speller.is_right("color", "en-US"));
        assert!(speller.is_right("Peão", "pt") && !speller.is_right("piao", "pt-PT"));
        assert_eq!(
            speller.wrong("<p>peão <i lang='ja'>go</i> bispo rei</p>", "pt"),
            [29..34, 35..38]
        );
    }

    #[test]
    fn a_word_that_is_taught_outlives_the_program_and_an_ignored_one_does_not() {
        let folder = Folder::new("ensinar");
        folder.add("pt_BR", "1\npeão\n");
        std::fs::create_dir_all(folder.0.join("user_dictionaries")).unwrap();
        // As Sigil left it, but for the end of the last line.
        std::fs::write(folder.0.join(LISTS).join(FIRST_LIST), "gambito").unwrap();
        let mut speller = Speller::new(folder.0.clone());
        assert!(!speller.is_right("zugzwang", "pt"));
        speller.learn("zugzwang").unwrap();
        speller.learn("zugzwang").unwrap();
        speller.ignore("fianqueto");
        for word in ["zugzwang", "Zugzwang", "ZUGZWANG", "Gambito", "fianqueto"] {
            assert!(speller.is_right(word, "pt"), "{word}");
        }
        assert!(!speller.is_right("zugZwang", "pt"));
        speller.forget();
        assert!(!speller.is_right("fianqueto", "pt"));
        let words = std::fs::read_to_string(folder.0.join(LISTS).join(FIRST_LIST)).unwrap();
        assert_eq!(words, "gambito\nzugzwang\n");
        assert!(Speller::new(folder.0.clone()).is_right("zugzwang", "pt"));
    }

    #[test]
    fn a_dictionary_is_added_from_disk_and_a_wrong_one_is_refused() {
        let (from, to) = (Folder::new("origem"), Folder::new("destino"));
        from.add("pt_BR", "1\npeão\n");
        let mut speller = Speller::new(to.0.clone());
        assert!(!speller.knows("pt-BR"));
        let words = from.0.join(LEXICONS).join("pt_BR.dic");
        assert_eq!(speller.add(&words).unwrap(), ["pt_BR"]);
        assert!(speller.is_right("peão", "pt-BR") && !speller.is_right("piao", "pt-BR"));
        std::fs::remove_file(words.with_extension("aff")).unwrap();
        assert!(speller.add(&words).unwrap_err().contains("pt_BR.aff"));
        assert!(speller.add(&from.0.join("nada.oxt")).is_err());
    }
}
