//! The keys of the commands: the ones they come with, and the ones the user
//! chose instead.

use std::collections::{BTreeMap, HashMap};

use eframe::egui::{Context, Key, KeyboardShortcut, Modifiers};

use crate::automate::LISTS_WITH_KEYS;
use crate::browser::BOOK;
use crate::checkpoints::CHECKPOINTS;
use crate::help::HELP;
use crate::here::{ADD_CLIP, IMAGE, REPAIR, WRAP};
use crate::lang::Words;
use crate::plugins::PLUGINS_WITH_KEYS;
use crate::spelling::SPELLING;
use crate::tools::{INDEXING, OF_EPUB3, REFORMAT, TOOLS, TYPES};
use crate::view::{PAGE, PANES, TABS, ZOOM};
use crate::{
    CTRL, Command, EDIT, EDIT_BOOK, Entry, FILE, MANAGERS, PREFERENCES, SEARCH, SEARCH_HERE,
    SHELVES, chess, format, ini,
};

/// The keys the user has in place of the usual, by the name of the command. No
/// text is no keys.
pub type Chosen = BTreeMap<String, String>;

/// The commands that may have keys, under the name of their menu.
pub fn groups() -> Vec<(&'static str, Vec<&'static Entry>)> {
    let flat = |tables: &[&'static [Entry]]| tables.iter().copied().flatten().collect();
    vec![
        ("File", flat(&[&FILE])),
        ("Edit", flat(&[&EDIT, &EDIT_BOOK, &PREFERENCES])),
        (
            "Insert",
            flat(&[&format::INSERT, &format::LISTENED, &SHELVES, &ADD_CLIP, &format::CLIPS]),
        ),
        ("Format", format::FORMAT.iter().copied().chain(TITLES).flatten().collect()),
        ("Search", flat(&[&SEARCH, &SEARCH_HERE, &format::PLACES])),
        ("Book", flat(&[&BOOK])),
        ("Tools", flat(&[&TOOLS, &REPAIR, &INDEXING, &TYPES, &REFORMAT, &OF_EPUB3, &SPELLING])),
        ("Checkpoints", flat(&[&CHECKPOINTS])),
        ("Plugins", flat(&[&MANAGERS[..1], &PLUGINS_WITH_KEYS])),
        ("Automation", flat(&[&MANAGERS[1..], &LISTS_WITH_KEYS])),
        ("Chess", chess::entries().collect()),
        ("View", flat(&[&ZOOM, &TABS, &PAGE, &PANES, &WRAP, &IMAGE[1..]])),
        ("Help", flat(&[&HELP])),
    ]
}

const TITLES: [&[Entry]; 2] = [&format::HEADINGS, &format::CASES];

fn entries() -> impl Iterator<Item = &'static Entry> {
    groups().into_iter().flat_map(|(_, entries)| entries)
}

/// What a command is called where its keys are stored.
fn name(entry: &Entry) -> &'static str {
    entry.label.trim_end_matches("...")
}

/// The keys of a command, for who chose these.
pub fn of(chosen: &Chosen, entry: &Entry) -> Option<KeyboardShortcut> {
    match chosen.get(name(entry)) {
        Some(keys) if !entry.command.is_of_the_field() => read(keys),
        _ => entry.keys,
    }
}

/// Gives a command these keys, or none, and takes them from the ones that had
/// them, which it tells.
pub fn give(
    chosen: &mut Chosen,
    entry: &Entry,
    keys: Option<KeyboardShortcut>,
) -> Vec<&'static Entry> {
    let losers = keys.map_or(Vec::new(), |keys| losers(chosen, entry, keys));
    for (entry, keys) in losers.iter().map(|loser| (*loser, None)).chain([(entry, keys)]) {
        if keys == entry.keys {
            chosen.remove(name(entry));
        } else {
            chosen.insert(name(entry).into(), keys.map_or(String::new(), write));
        }
    }
    losers
}

/// The ones that would lose their keys to a command.
pub fn losers(chosen: &Chosen, entry: &Entry, keys: KeyboardShortcut) -> Vec<&'static Entry> {
    let others = entries().filter(|other| other.command != entry.command);
    others.filter(|other| of(chosen, other) == Some(keys)).collect()
}

/// What a command is called in the words of the user.
pub fn label(words: &Words, entry: &Entry) -> String {
    let numbered = [
        ("Clip ", "Clip %1"),
        ("Run Plugin ", "Run Plugin %1"),
        ("Run Automate List ", "Run Automate List %1"),
    ];
    let numbered = numbered.iter().find_map(|(prefix, said)| {
        let number = entry.label.strip_prefix(prefix)?;
        number.parse::<u8>().ok()?;
        Some(words.with(said, number))
    });
    let label = numbered.unwrap_or_else(|| words.get(entry.label).to_string());
    label.trim_end_matches("...").to_string()
}

/// Why keys can be of no command, in English, if they cannot.
pub fn refusal(keys: KeyboardShortcut) -> Option<&'static str> {
    let Modifiers { alt, command, mac_cmd, ctrl, .. } = keys.modifiers;
    let is_plain = !(alt || command || mac_cmd || ctrl);
    let is_function = write_key(keys.logical_key).trim_start_matches('F').parse::<u8>().is_ok()
        && write_key(keys.logical_key).starts_with('F');
    let is_of_the_field =
        entries().any(|entry| entry.command.is_of_the_field() && entry.keys == Some(keys));
    if is_of_the_field {
        Some("These keys always do the same in a text and cannot be changed.")
    } else if is_plain && !is_function {
        Some("These keys are for writing. Use them with Ctrl or Alt.")
    } else {
        None
    }
}

/// Whether a key does nothing by itself, or is needed to move around.
pub fn is_no_key(key: Key) -> bool {
    use Key::{
        AltLeft, AltRight, CapsLock, ControlLeft, ControlRight, Escape, Fn, NumLock, ScrollLock,
        ShiftLeft, ShiftRight, SuperLeft, SuperRight, Tab,
    };
    matches!(
        key,
        AltLeft
            | AltRight
            | CapsLock
            | ControlLeft
            | ControlRight
            | Escape
            | Fn
            | NumLock
            | ScrollLock
            | ShiftLeft
            | ShiftRight
            | SuperLeft
            | SuperRight
            | Tab
    )
}

/// The keys as an event has them, without what depends on the system.
pub fn pressed(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    let Modifiers { alt, shift, command, ctrl, .. } = modifiers;
    let ctrl = ctrl && !command;
    KeyboardShortcut::new(Modifiers { alt, shift, command, ctrl, mac_cmd: false }, key)
}

/// The keys of every command, for whoever has to look them up.
pub struct Keys(Vec<(Command, KeyboardShortcut)>);

impl Keys {
    pub fn new(chosen: &Chosen) -> Keys {
        let mut keys: Vec<_> =
            entries().filter_map(|entry| Some((entry.command, of(chosen, entry)?))).collect();
        // The ones with more to hold first, for the others would take them too.
        keys.sort_by_key(|(_, keys)| {
            std::cmp::Reverse(u8::from(keys.modifiers.shift) + u8::from(keys.modifiers.alt))
        });
        Keys(keys)
    }

    pub fn of(&self, command: Command) -> Option<KeyboardShortcut> {
        self.0.iter().find(|(own, _)| *own == command).map(|(_, keys)| *keys)
    }

    /// The command whose keys were just pressed.
    pub fn pressed(&self, ctx: &Context) -> Option<Command> {
        let mut own = self.0.iter().filter(|(command, _)| !command.is_of_the_field());
        let is_taken =
            |keys: &KeyboardShortcut| ctx.input_mut(|input| input.consume_shortcut(keys));
        own.find(|(_, keys)| is_taken(keys) || twin(*keys).is_some_and(|keys| is_taken(&keys)))
            .map(|(command, _)| *command)
    }

    /// The ones the page of a chapter leaves to the window, as it writes them.
    pub fn of_page(&self) -> Vec<String> {
        let own = self.0.iter().filter(|(command, _)| !command.is_of_the_field());
        own.flat_map(|(_, keys)| all_as_page(*keys)).collect()
    }

    /// The command of the keys as the page wrote them.
    pub fn by_page(&self, written: &str) -> Option<Command> {
        let is_it = |keys| all_as_page(keys).any(|own| own == written);
        self.0.iter().find(|(_, keys)| is_it(*keys)).map(|(own, _)| *own)
    }
}

/// How the keys are shown to the user.
pub fn told(ctx: &Context, keys: KeyboardShortcut) -> String {
    // "Ctrl+/", which egui would write as "Ctrl+Slash".
    let key = keys.logical_key;
    ctx.format_shortcut(&keys).replace(key.name(), key.symbol_or_name())
}

/// What egui and Qt call by different names.
const NAMES: [(Key, &str); 4] =
    [(Key::PageUp, "PgUp"), (Key::PageDown, "PgDown"), (Key::Delete, "Del"), (Key::Insert, "Ins")];

fn write_key(key: Key) -> &'static str {
    let other = NAMES.iter().find(|(own, _)| *own == key);
    other.map_or_else(|| key.symbol_or_name(), |(_, name)| name)
}

/// The keys as they are stored, which is as Qt writes them.
fn write(keys: KeyboardShortcut) -> String {
    let Modifiers { alt, ctrl, shift, command, .. } = keys.modifiers;
    let mut text = String::new();
    for (is_held, name) in [(command, "Ctrl+"), (ctrl, "Meta+"), (alt, "Alt+"), (shift, "Shift+")] {
        if is_held {
            text += name;
        }
    }
    text + write_key(keys.logical_key)
}

fn read(text: &str) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    let mut rest = text.trim();
    while let Some((name, others)) = rest.split_once('+').filter(|(name, _)| !name.is_empty()) {
        modifiers = modifiers.plus(match name {
            "Ctrl" => CTRL,
            "Meta" => Modifiers::CTRL,
            "Alt" => Modifiers::ALT,
            "Shift" => Modifiers::SHIFT,
            _ => return None,
        });
        rest = others;
    }
    let other = NAMES.iter().find(|(_, name)| *name == rest);
    let key = other.map(|(key, _)| *key).or_else(|| Key::from_name(rest))?;
    Some(KeyboardShortcut::new(modifiers, key))
}

/// The same with the other sign of a key that has `=` and `+`: which of them it
/// gives depends on the keyboard, and on the part of it.
fn twin(keys: KeyboardShortcut) -> Option<KeyboardShortcut> {
    let is_it = keys.logical_key == Key::Equals;
    is_it.then_some(KeyboardShortcut { logical_key: Key::Plus, ..keys })
}

/// All the ways the page may write these keys.
fn all_as_page(keys: KeyboardShortcut) -> impl Iterator<Item = String> {
    let twin = twin(keys).into_iter().flat_map(|twin| {
        let raised = KeyboardShortcut { modifiers: twin.modifiers.plus(Modifiers::SHIFT), ..twin };
        [twin, raised]
    });
    [keys].into_iter().chain(twin).map(write_as_page)
}

/// The keys as the script of the page writes them, by the name a browser has
/// for the key.
fn write_as_page(keys: KeyboardShortcut) -> String {
    let own = write(keys);
    let modifiers = own.strip_suffix(write_key(keys.logical_key)).unwrap_or_default();
    let key = match keys.logical_key {
        Key::Space => " ".to_string(),
        key if key.symbol_or_name().chars().count() == 1 => key.symbol_or_name().to_lowercase(),
        key => key.name().to_string(),
    };
    format!("{modifiers}{key}")
}

/// The keys that the user of Sigil has in place of its own, out of its settings.
pub fn of_sigil(text: &str) -> Chosen {
    let stored: Vec<(String, Option<KeyboardShortcut>)> = ini::read(text, "shortcuts")
        .into_iter()
        .filter_map(|mut values| {
            let id = values.remove("id")?;
            Some((id, read(&values.remove("keySequence").unwrap_or_default())))
        })
        .collect();
    let mut shared: HashMap<KeyboardShortcut, usize> = HashMap::new();
    for keys in stored.iter().filter_map(|(_, keys)| *keys) {
        *shared.entry(keys).or_default() += 1;
    }
    let mut chosen = Chosen::new();
    for (id, keys) in stored {
        // Sigil lets two commands have the same keys, which then do nothing.
        if keys.is_some_and(|keys| shared[&keys] > 1) {
            continue;
        }
        let Some(entry) = entry_of_sigil(&id) else { continue };
        if !entry.command.is_of_the_field() && keys != entry.keys {
            chosen.insert(name(entry).into(), keys.map_or(String::new(), write));
        }
    }
    chosen
}

fn entry_of_sigil(id: &str) -> Option<&'static Entry> {
    let id = id.strip_prefix("MainWindow.")?;
    let numbered = [
        ("Clip", "Clip "),
        ("Plugins.RunPlugin", "Run Plugin "),
        ("RunAutomate", "Run Automate List "),
    ];
    let numbered = numbered.iter().find_map(|(prefix, label)| {
        let number: u8 = id.strip_prefix(prefix)?.parse().ok()?;
        Some(format!("{label}{number}"))
    });
    let label = numbered.or_else(|| {
        let own = OF_SIGIL.iter().find(|(own, _)| *own == id)?;
        Some(own.1.to_string())
    })?;
    entries().find(|entry| entry.label == label)
}

/// What Sigil calls each command where it stores its keys.
const OF_SIGIL: [(&str, &str); 157] = [
    ("SaveACopy", "Save A Copy..."),
    ("Print", "Print..."),
    ("Close", "Close Book"),
    ("CloseOtherTabs", "Close Other Tabs"),
    ("NextTab", "Next Tab"),
    ("PreviousTab", "Previous Tab"),
    ("NextResource", "Next File"),
    ("PreviousResource", "Previous File"),
    ("PasteClipboardHistory", "Paste From Clipboard History..."),
    ("ZoomIn", "Zoom In"),
    ("ZoomOut", "Zoom Out"),
    ("ZoomReset", "Zoom Reset"),
    ("FindNextInFile", "Find Next In File"),
    ("ReplaceNextInFile", "Replace Next In File"),
    ("ReplaceAllInFile", "Replace All In File"),
    ("CountInFile", "Count All In File"),
    ("UserGuide", "User Guide..."),
    ("SigilWebsite", "Sigil Website..."),
    ("Donate", "Donate..."),
    ("About", "About..."),
    ("FocusOnCodeView", "Focus on CodeView"),
    ("FocusOnBookBrowser", "Focus on BookBrowser"),
    ("FocusOnPreview", "Focus on Preview"),
    ("FocusOnClips", "Focus on Clips Window"),
    ("InsertClip", "Aria Clip..."),
    ("InsertRole", "Role..."),
    ("CustomLayout", "Create a Custom Empty Epub"),
    ("LaunchExternalXEditor", "Launch External Xhtml Editor"),
    ("RebaseManifestIDs", "Rebase OPF Manifest IDs on Current Filenames"),
    ("UpdateManifestMediaTypes", "Update OPF Manifest Media Types"),
    ("HideFind", "Hide Find & Replace..."),
    ("RestartSearch", "Restart Current Search"),
    ("BookBrowser.RERename", "RegEx Rename..."),
    ("NewDefault", "New"),
    ("NewEpub2", "New EPUB 2"),
    ("NewEpub3", "New EPUB 3"),
    ("NewHTMLFile", "Add Blank HTML File"),
    ("NewCSSFile", "Add Blank Stylesheet"),
    ("NewJSFile", "Add Blank Javascript"),
    ("NewSVGFile", "Add Blank SVG Image"),
    ("AddExistingFile", "Add Existing Files..."),
    ("StandardizeEpub", "Restructure Epub to Sigil Norm"),
    ("UseStandardFileExtensions", "Use Standard File Extensions"),
    ("Open", "Open..."),
    ("Save", "Save"),
    ("SaveAs", "Save As..."),
    ("Exit", "Exit"),
    ("InsertId", "ID..."),
    ("DeleteLine", "Delete Line"),
    ("InsertFile", "File..."),
    ("InsertSpecialCharacter", "Special Character..."),
    ("InsertHyperlink", "Link..."),
    ("MarkForIndex", "Mark For Index"),
    ("SplitSection", "Split At Cursor"),
    ("InsertSGFSectionMarker", "Insert Split Marker"),
    ("SplitOnSGFSectionMarkers", "Split At Markers"),
    ("InsertClosingTag", "Closing Tag"),
    ("Preferences", "Preferences..."),
    ("Find", "Find and Replace..."),
    ("FindNext", "Find Next"),
    ("FindPrevious", "Find Previous"),
    ("ReplaceCurrent", "Replace"),
    ("ReplaceNext", "Replace/Find Next"),
    ("ReplacePrevious", "Replace/Find Previous"),
    ("ReplaceAll", "Replace All"),
    ("Count", "Count All"),
    ("DryRunReplaceAll", "Dry Run Replace All"),
    ("FilterReplaceAll", "Filter Replacements"),
    ("MarkSelection", "Mark Selected Text"),
    ("GoToLine", "Go To Line..."),
    ("BookmarkLocation", "Bookmark Location"),
    ("GoToLinkOrStyle", "Go To Link Or Style"),
    ("GoBackFromLinkOrStyle", "Back"),
    ("Bold", "Bold"),
    ("Italic", "Italic"),
    ("Underline", "Underline"),
    ("Strikethrough", "Strikethrough"),
    ("Subscript", "Subscript"),
    ("Superscript", "Superscript"),
    ("AlignLeft", "Align Left"),
    ("AlignCenter", "Center"),
    ("AlignRight", "Align Right"),
    ("AlignJustify", "Justify"),
    ("InsertNumberedList", "Numbered List"),
    ("InsertBulletedList", "Bulleted List"),
    ("IncreaseIndent", "Increase Indent"),
    ("DecreaseIndent", "Decrease Indent"),
    ("TextDirectionLTR", "Text Direction LTR"),
    ("TextDirectionRTL", "Text Direction RTL"),
    ("TextDirectionDefault", "Text Direction Default"),
    ("RemoveFormatting", "Remove Formatting"),
    ("RemoveTagPair", "Remove Tag Pair"),
    ("Heading1", "Heading 1"),
    ("Heading2", "Heading 2"),
    ("Heading3", "Heading 3"),
    ("Heading4", "Heading 4"),
    ("Heading5", "Heading 5"),
    ("Heading6", "Heading 6"),
    ("HeadingNormal", "Normal"),
    ("CasingLowercase", "Lowercase"),
    ("CasingUppercase", "Uppercase"),
    ("CasingTitlecase", "Titlecase"),
    ("CasingCapitalize", "Capitalize"),
    ("AddCover", "Add Cover..."),
    ("MetaEditor", "Metadata Editor..."),
    ("EditTOC", "Edit Table Of Contents..."),
    ("GenerateTOC", "Generate Table Of Contents..."),
    ("CreateHTMLTOC", "Create HTML from Table Of Contents"),
    ("WellFormedCheckEpub", "Well-Formed Check EPUB"),
    ("ValidateStylesheetsWithW3C", "Validate Stylesheets With W3C"),
    ("MendPrettifyHTML", "Mend and Prettify All HTML Files"),
    ("MendHTML", "Mend All HTML Files"),
    ("UpdateManifestProperties", "Update Manifest Properties"),
    ("NCXGuideFromNav", "Generate NCX/Guide for epub2 e-readers"),
    ("RemoveNCXGuide", "Remove the NCX and Guide"),
    ("RemoveNavFromGuide", "Remove Nav from Reading Order"),
    ("AddNavToSpine", "Add Nav to Reading Order"),
    ("AddNavToSpineNonLinear", "Add Nav to Reading Order with linear=\"no\""),
    ("SpellcheckEditor", "Spellcheck..."),
    ("Spellcheck", "Next Misspelled Word"),
    ("AddMispelledWord", "Add Misspelled Word"),
    ("IgnoreMispelledWord", "Ignore Misspelled Word"),
    ("ClearIgnoredWords", "Clear Ignored Words"),
    ("Reports", "Reports..."),
    ("SearchEditor", "Saved Searches..."),
    ("ClipEditor", "Clip Editor..."),
    ("AddToIndex", "Add To Index Editor"),
    ("CreateIndex", "Create Index"),
    ("DeleteUnusedMedia", "Delete Unused Media Files..."),
    ("DeleteUnusedStyles", "Delete Unused Stylesheet Selectors..."),
    ("CloseTab", "Close Tab"),
    ("CreateCheckpoint", "Create Checkpoint for Epub"),
    ("RestoreFromCheckpoint", "Restore Epub from previous Checkpoint"),
    ("CompareToCheckpoint", "Compare Epub against Previous Checkpoint"),
    ("ManageCheckpointRepository", "Manage Checkpoint Repositories"),
    ("EditCheckpointDescription", "Edit Checkpoint Descriptions"),
    ("ShowCheckpointLog", "Show Log of Checkpoints"),
    ("ChessInsertDiagram", "Insert Diagram..."),
    ("ChessSelectionToDiagram", "Convert Selection to Diagram"),
    ("ChessCopyFen", "Copy Position as FEN"),
    ("ChessImportPgn", "Import PGN..."),
    ("ChessExportPgn", "Export PGN..."),
    ("ChessBuildBook", "Rebuild Book from PGN"),
    ("ChessTranslateBook", "Translate Book..."),
    ("ChessExportHtml", "Single HTML File..."),
    ("ChessExportHtmlFolder", "Folder of HTML..."),
    ("ChessExportPdf", "PDF..."),
    ("ChessDiagnostics", "Diagnostics..."),
    ("ChessReadDiagram", "Read Diagram from Image..."),
    ("ChessReadAllDiagrams", "Read All Diagrams in Book..."),
    ("ChessAnalysePosition", "Analyse Position"),
    ("ChessAnalyseGame", "Analyse Game..."),
    ("ChessFontManager", "Manage Chess Fonts..."),
    ("ChessEngineSetup", "Chess Engine..."),
    ("ChessBookStyle", "Book Style..."),
    ("ChessValidate", "Validate Chess"),
    ("ChessFlipBoard", "Flip Board"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CTRL_ALT, CTRL_SHIFT};

    fn entry(label: &str) -> &'static Entry {
        entries().find(|entry| entry.label == label).unwrap()
    }

    fn keys(text: &str) -> KeyboardShortcut {
        read(text).unwrap()
    }

    #[test]
    fn no_two_commands_have_the_same_keys_or_name() {
        let own = || entries().filter(|entry| !entry.command.is_of_the_field());
        for (place, entry) in entries().enumerate() {
            let mut others = entries().skip(place + 1);
            let same = others.find(|it| it.keys.is_some() && it.keys == entry.keys);
            assert_eq!(same.map(|it| it.label), None, "{}", entry.label);
        }
        for (place, entry) in own().enumerate() {
            let same = own().skip(place + 1).any(|it| name(it) == name(entry));
            assert!(!same, "{}", entry.label);
            let twice = own().skip(place + 1).any(|it| it.command == entry.command);
            assert!(!twice, "{}", entry.label);
        }
    }

    #[test]
    fn keys_are_read_as_they_are_written() {
        for (text, modifiers, key) in [
            ("Ctrl+Shift+M", CTRL_SHIFT, Key::M),
            ("Ctrl+Alt+PgDown", CTRL_ALT, Key::PageDown),
            ("Ctrl++", CTRL, Key::Plus),
            ("Ctrl+/", CTRL, Key::Slash),
            ("Alt+Del", Modifiers::ALT, Key::Delete),
            ("F12", Modifiers::NONE, Key::F12),
        ] {
            assert_eq!(read(text), Some(KeyboardShortcut::new(modifiers, key)), "{text}");
            assert_eq!(write(keys(text)), text);
        }
        for text in ["", "Ctrl+", "Ctrl+K, Ctrl+C", "Nada+A"] {
            assert_eq!(read(text), None, "{text}");
        }
        for entry in entries() {
            assert_eq!(entry.keys.map(write).and_then(|text| read(&text)), entry.keys);
        }
    }

    #[test]
    fn keys_go_from_one_command_to_another() {
        let mut chosen = Chosen::new();
        let (bold, title) = (entry("Bold"), entry("Titlecase"));
        let losers = give(&mut chosen, title, Some(keys("Ctrl+B")));
        assert_eq!(losers.iter().map(|it| it.label).collect::<Vec<_>>(), ["Bold"]);
        assert_eq!((of(&chosen, bold), of(&chosen, title)), (None, Some(keys("Ctrl+B"))));
        let found = Keys::new(&chosen);
        assert_eq!(found.of(title.command), Some(keys("Ctrl+B")));
        assert_eq!(found.of(bold.command), None);
        // What is as it came is not stored.
        give(&mut chosen, bold, bold.keys);
        assert!(chosen.is_empty(), "{chosen:?}");
    }

    #[test]
    fn what_a_text_needs_is_of_no_command() {
        for text in ["A", "Shift+/", "PgUp", "Ctrl+C", "Ctrl+Z", "Del"] {
            assert!(refusal(keys(text)).is_some(), "{text}");
        }
        for text in ["F9", "Shift+F3", "Ctrl+L", "Alt+PgUp"] {
            assert_eq!(refusal(keys(text)), None, "{text}");
        }
        // Not even if the settings say so.
        let chosen = Chosen::from([("Copy".into(), "Ctrl+L".into())]);
        assert_eq!(of(&chosen, entry("Copy")), entry("Copy").keys);
    }

    #[test]
    fn the_page_knows_the_keys_by_its_own_names() {
        let own = Keys::new(&Chosen::new());
        let written = own.of_page();
        for expected in ["Ctrl+s", "Ctrl+Shift+m", "F3", "Ctrl+ ", "Ctrl+/"] {
            assert!(written.iter().any(|keys| keys == expected), "{expected}");
        }
        assert!(!written.iter().any(|keys| keys == "Ctrl+c" || keys == "Delete"));
        assert!(own.by_page("Ctrl+s") == Some(Command::Save));
        assert!(own.by_page("Ctrl+9").is_none());
    }

    #[test]
    fn the_keys_of_sigil_come_when_they_are_not_the_usual() {
        let text = "[shortcuts]\n1\\id=MainWindow.Bold\n1\\keySequence=Ctrl+B\n\
                    2\\id=MainWindow.CasingTitlecase\n2\\keySequence=Ctrl+L\n\
                    3\\id=MainWindow.Italic\n3\\keySequence=\n\
                    4\\id=MainWindow.Clip12\n4\\keySequence=Ctrl+Alt+F2\n\
                    5\\id=MainWindow.GoBackFromLinkOrStyle\n5\\keySequence=Ctrl+\\\\\n\
                    6\\id=MainWindow.Nada\n6\\keySequence=F8\n\
                    7\\id=MainWindow.Copy\n7\\keySequence=F7\n\
                    8\\id=MainWindow.MarkSelection\n8\\keySequence=Ctrl+Shift+M\n\
                    9\\id=MainWindow.DecreaseIndent\n9\\keySequence=Ctrl+Shift+M\nsize=9\n";
        let expected = [("Clip 12", "Ctrl+Alt+F2"), ("Italic", ""), ("Titlecase", "Ctrl+L")];
        let expected = expected.map(|(name, keys)| (name.to_string(), keys.to_string()));
        assert_eq!(of_sigil(text), Chosen::from(expected));
    }

    #[test]
    fn every_command_sigil_has_too_is_known_by_its_name() {
        for (id, label) in OF_SIGIL {
            assert!(entries().any(|entry| entry.label == label), "{id}");
        }
        for id in ["MainWindow.Clip60", "MainWindow.Plugins.RunPlugin10", "MainWindow.RunAutomate3"]
        {
            assert!(entry_of_sigil(id).is_some(), "{id}");
        }
    }
}
