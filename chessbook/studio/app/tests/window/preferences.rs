//! What the user prefers, and what comes of it.

use std::collections::HashMap;

use chessbook_studio::lang::LANGUAGES;
use chessbook_studio::prefs::Preferences;
use eframe::App;
use eframe::egui::MissingGlyphPolicy;

use super::*;

/// What the program stores when it closes.
#[derive(Default)]
struct Memory(HashMap<String, String>);

impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_string(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

fn page(window: &mut Window, name: &str) {
    press(window, NONE, Key::F5);
    button(window, name);
}

/// Lets the window say things in letters this computer may have no font for.
fn allow_any_letter(window: &Window) {
    window.ctx.set_missing_glyph_policy(MissingGlyphPolicy::Tofu);
}

fn fill(window: &mut Window, label: &str, text: &str) {
    window.get_by_role_and_label(Role::TextInput, label).focus();
    window.run();
    press(window, CTRL, Key::A);
    window.event(Event::Text(text.into()));
    window.run();
}

fn has(window: &Window, label: &str) -> bool {
    window.query_by_label_contains(label).is_some()
}

#[test]
fn a_command_takes_the_keys_of_another() {
    let sample = Sample::with("teclas", "<body><p>um dois</p></body>", "<p>b</p>");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    page(&mut window, "Keyboard Shortcuts");
    fill(&mut window, "Filter", "titlecase");
    click(&mut window, "Titlecase, Format");
    // One for writing is of no command, and Escape only gives up on the keys.
    button(&mut window, "New keys...");
    press(&mut window, NONE, Key::A);
    assert!(has(&window, "These keys are for writing."));
    button(&mut window, "A");
    press(&mut window, NONE, Key::Escape);
    button(&mut window, "New keys...");
    press(&mut window, CTRL, Key::B);
    assert!(has(&window, "These keys are now of: Bold"));
    button(&mut window, "Assign");
    assert!(has(&window, "No longer has keys: Bold"));
    button(&mut window, "OK");

    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, CTRL, Key::A);
    press(&mut window, CTRL, Key::B);
    assert_eq!(text(&window, "a.xhtml"), "<body><p>Um Dois</p></body>");
    // And as they came, if the user wants it.
    page(&mut window, "Keyboard Shortcuts");
    button(&mut window, "Reset All");
    button(&mut window, "OK");
    press(&mut window, CTRL, Key::Home);
    (0..9).for_each(|_| press(&mut window, NONE, Key::ArrowRight));
    (0..2).for_each(|_| press(&mut window, SHIFT, Key::ArrowRight));
    press(&mut window, CTRL, Key::B);
    let bold = text(&window, "a.xhtml");
    assert!(bold.contains(">Um</") && bold.contains(" Dois</p>"), "{bold}");
}

#[test]
fn nothing_changes_when_the_user_gives_up() {
    let mut window = window(None);
    page(&mut window, "General Settings");
    click(&mut window, "Version 2");
    button(&mut window, "Cancel");
    press(&mut window, CTRL, Key::N);
    assert!(window.state().book().unwrap().package().is_epub3());
    page(&mut window, "General Settings");
    click(&mut window, "Version 2");
    button(&mut window, "OK");
    press(&mut window, CTRL, Key::N);
    assert!(!window.state().book().unwrap().package().is_epub3());
}

#[test]
fn a_broken_chapter_is_mended_when_the_book_opens_and_when_it_is_saved() {
    let good = "<html><head><title>t</title></head><body><p>b\u{A0}c</p></body></html>";
    let sample = Sample::with("reparar", "<p>a &nbsp;<b>x</p>", good);
    let mut window = window(None);
    let own = Preferences { mends_on_open: true, mends_on_save: true, ..Preferences::default() };
    window.state_mut().adopt(own);
    answer(&mut window, &sample.0);
    press(&mut window, CTRL, Key::O);
    assert!(text(&window, "a.xhtml").contains("<p>a &#160;<b>x</b></p>"));
    assert!(has(&window, "Chapters mended: 1") && is_modified(&window));
    // What can be read is left as it is.
    assert_eq!(text(&window, "b.xhtml"), good);

    click(&mut window, "a.xhtml");
    write(&mut window, "<i>");
    press(&mut window, CTRL, Key::S);
    let saved = sample.text("a.xhtml");
    assert!(saved.starts_with("<?xml") && saved.contains("</i>"), "{saved}");
    assert_eq!(saved, text(&window, "a.xhtml"));
    assert!(!is_modified(&window));
}

#[test]
fn letters_are_kept_as_the_entities_the_user_adds() {
    let sample = Sample::with("entidades", "<p>a — b</p>", "<p>b</p>");
    let mut window = window(Some(&sample.0));
    page(&mut window, "Preserve Entities");
    fill(&mut window, "Entity", "&amp;");
    button(&mut window, "Add");
    assert!(has(&window, "This is not an entity of one letter"));
    fill(&mut window, "Entity", "&#8212;");
    button(&mut window, "Add");
    button(&mut window, "OK");
    menu(&mut window, "Tools", "Mend All HTML Files");
    assert!(text(&window, "a.xhtml").contains("<p>a &#8212; b</p>"));
}

#[test]
fn the_lists_of_words_change_on_disk_only_with_ok() {
    let user = Folder::new("listas");
    std::fs::create_dir_all(user.0.join("user_dictionaries")).unwrap();
    user.write("user_dictionaries/default", "roque\n");
    user.write("user_dictionaries/velha", "xeque\n");
    let mut window = window(None);
    window.state_mut().set_user_folder(&user.0);
    let change = |window: &mut Window| {
        page(window, "Spellcheck Dictionaries");
        fill(window, "Word", "enxadrista");
        button(window, "Add Word");
        click(window, "roque");
        fill(window, "Word", "roques");
        button(window, "Change Word");
        fill(window, "Name of the list", "a/b");
        button(window, "Add List");
        assert!(has(window, "A filename cannot contains"));
        fill(window, "Name of the list", "nova");
        button(window, "Add List");
        fill(window, "Word", "peão");
        button(window, "Add Word");
        button(window, "Teach new words to it");
        window.get_all_by_role_and_label(Role::Button, "velha").next().unwrap().click();
        window.run();
        button(window, "Remove List");
        assert!(has(window, "will be deleted when you press OK: velha"));
    };
    change(&mut window);
    button(&mut window, "Cancel");
    assert_eq!(user.read("user_dictionaries/default"), "roque\n");
    assert_eq!(user.read("user_dictionaries/velha"), "xeque\n");
    change(&mut window);
    button(&mut window, "OK");
    assert_eq!(user.read("user_dictionaries/default"), "roques\nenxadrista\n");
    assert_eq!(user.read("user_dictionaries/nova"), "peão\n");
    assert!(!user.0.join("user_dictionaries/velha").exists());

    page(&mut window, "Spellcheck Dictionaries");
    fill(&mut window, "Name of the list", "outra");
    button(&mut window, "Rename");
    button(&mut window, "OK");
    assert!(!user.0.join("user_dictionaries/default").exists());
    assert_eq!(user.read("user_dictionaries/outra"), "roques\nenxadrista\n");
}

#[test]
fn a_long_line_goes_on_to_the_side_if_it_does_not_wrap() {
    let line = format!("<p>{}</p>\n<p>fim</p>", "palavra ".repeat(100));
    let sample = Sample::with("linha", &line, "<p>b</p>");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    let own = Preferences { wraps: false, ..Preferences::default() };
    window.state_mut().adopt(own);
    window.run();
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, CTRL, Key::Home);
    // The next row is the next line.
    press(&mut window, NONE, Key::ArrowDown);
    assert_at(&window, 2, 1);
    press(&mut window, NONE, Key::ArrowUp);
    press(&mut window, NONE, Key::End);
    window.run();
    assert_at(&window, 1, 808);
    // The end of the line is in sight, and is what is clicked.
    let place = window.get_by_role(Role::MultilineTextInput).rect();
    let at = Pos2::new(place.center().x, place.top() + 8.0);
    for pressed in [true, false] {
        window.event(Event::PointerMoved(at));
        window.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: NONE,
        });
        window.run();
    }
    let said = window.get_by_label_contains("Line 1, column ").value().unwrap();
    let column: usize = said.rsplit(' ').next().unwrap().parse().unwrap();
    assert!((600..808).contains(&column), "{said}");
}

#[test]
fn what_is_preferred_shows_in_the_window() {
    let sample = Sample::new("mostrar");
    let mut window = window(Some(&sample.0));
    allow_any_letter(&window);
    assert!(window.query_by_role_and_label(Role::Button, "Automation").is_some());
    page(&mut window, "Appearance");
    click(&mut window, "Show Automation menu.");
    choose_far(&mut window, "As the system", "Dark");
    button(&mut window, "Language");
    choose(&mut window, "As the system", "Português");
    button(&mut window, "OK");
    assert!(window.query_by_role_and_label(Role::Button, "Automação").is_none());
    assert!(window.query_by_role_and_label(Role::Button, "Arquivo").is_some());
    assert!(window.ctx.global_style().visuals.dark_mode);
}

#[test]
fn what_was_chosen_in_sigil_is_taken_once() {
    let sigil = Folder::new("do-sigil");
    let settings = "[user_preferences]\ndefault_version=2.0\nspell_check=true\n\
                    [shortcuts]\n1\\id=MainWindow.CasingTitlecase\n1\\keySequence=Ctrl+L\nsize=1\n";
    sigil.write("sigil_v6.ini", settings);
    let mut memory = Memory::default();
    let is_epub3 = |memory: &Memory| {
        let mut window = window(None);
        window.state_mut().restore(memory, &sigil.0);
        press(&mut window, CTRL, Key::N);
        (window.state().book().unwrap().package().is_epub3(), window)
    };
    let (new, mut first) = is_epub3(&memory);
    assert!(!new);
    page(&mut first, "Keyboard Shortcuts");
    fill(&mut first, "Filter", "Ctrl+L");
    assert!(has(&first, "Titlecase, Format, Ctrl+L"));
    button(&mut first, "General Settings");
    click(&mut first, "Version 3");
    button(&mut first, "OK");
    first.state_mut().save(&mut memory);
    // What Sigil says no longer matters.
    assert!(is_epub3(&memory).0);
}

#[test]
fn the_interface_is_in_the_language_chosen() {
    let sample = Sample::new("idioma");
    let mut window = window(Some(&sample.0));
    allow_any_letter(&window);
    page(&mut window, "Language");
    let language = "User Interface Language:";
    window.get_by_role_and_label(Role::ComboBox, language).click();
    window.run();
    assert!(has(&window, "日本語") && has(&window, "English"));
    button(&mut window, "Deutsch");
    button(&mut window, "OK");
    button(&mut window, "Datei");
    assert!(has(&window, "Buch schließen"));
}

#[test]
fn every_language_has_a_window_that_fits() {
    let sample = Sample::new("idiomas");
    let mut window = window(Some(&sample.0));
    allow_any_letter(&window);
    click(&mut window, "a.xhtml");
    for (code, _) in LANGUAGES {
        let own = Preferences { language: code.into(), ..Preferences::default() };
        window.state_mut().adopt(own);
        window.run();
        let words = Words::new(code);
        for title in ["File", "Tools"] {
            button(&mut window, words.get(title));
            let nodes = window.get_all_by_role(Role::Button).map(|node| node.rect());
            let (right, bottom) =
                nodes.fold((0.0, 0.0), |(x, y), at| (at.right().max(x), at.bottom().max(y)));
            assert!(right <= 1200.0 && bottom <= 700.0, "{code}, {title}: {right} × {bottom}");
            press(&mut window, NONE, Key::Escape);
        }
        assert!(has(&window, words.get("Book Browser")), "{code}");
    }
}
