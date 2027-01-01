//! The window as its user works it, without a real one.

mod chess;
mod commands;
mod correction;
mod formatting;
mod history;
mod inspection;
mod ollama;
mod plugins;
mod preferences;
#[path = "../../../../rust/core/src/vision/trained/sample.rs"]
mod sample;
mod translation;
mod turns;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chessbook_studio::{Studio, lang::Words};
use eframe::egui::{
    Event, Key, Modifiers, PointerButton, Pos2, ViewportCommand, ViewportEvent, ViewportId,
    accesskit::{Action, ActionRequest, Role},
    vec2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use sigil_chess::vision::classic;
use sigil_chess_io::archive::write_epub;
use studio_book::Book;

const OPF: &str = "<package version='3.0'><manifest>\
    <item id='a' href='a.xhtml' media-type='application/xhtml+xml'/>\
    <item id='b' href='b.xhtml' media-type='application/xhtml+xml'/></manifest>\
    <spine><itemref idref='b'/><itemref idref='a'/></spine></package>";

/// A book on disk that goes away with the test.
struct Sample(PathBuf);

impl Sample {
    fn new(name: &str) -> Sample {
        Sample::with(name, "<p>a</p>", "<p>b</p>")
    }

    fn with(name: &str, a: &str, b: &str) -> Sample {
        // Two tests may use one name at the same time.
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let (process, number) = (std::process::id(), MADE.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(format!("studio-{process}-{number}-{name}.epub"));
        let files = [
            ("mimetype", "application/epub+zip"),
            ("livro.opf", OPF),
            ("a.xhtml", a),
            ("b.xhtml", b),
            ("estilo.css", "p{}"),
        ];
        write_epub(&path, &files.map(|(path, data)| (path.to_string(), data.as_bytes()))).unwrap();
        Sample(path)
    }

    fn text(&self, path: &str) -> String {
        Book::open(&self.0).unwrap().text(path).unwrap()
    }
}

impl Drop for Sample {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Where the user keeps the clips, the searches and the checkpoints, which goes
/// away with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("studio-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Window = Harness<'static, Studio>;

fn window(book: Option<&Path>) -> Window {
    let mut studio = Studio::default();
    studio.words = Words::default();
    // Not the words the user taught the program, nor their clips.
    studio.set_user_folder(Path::new("nada"));
    if let Some(book) = book {
        studio.start(book);
    }
    let mut window = Harness::builder().with_size([1200.0, 700.0]).build_ui_state(
        |ui, studio: &mut Studio| {
            studio.mind_closing(ui.ctx());
            studio.show(ui);
        },
        studio,
    );
    window.run();
    window
}

fn click(window: &mut Window, label: &str) {
    window.get_by_label(label).click();
    window.run();
}

fn press(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    window.run();
}

/// Types at the start of the open file.
fn write(window: &mut Window, text: &str) {
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(window, Modifiers::COMMAND, Key::Home);
    window.event(Event::Text(text.into()));
    window.run();
}

fn text(window: &Window, path: &str) -> String {
    window.state().book().unwrap().text(path).unwrap()
}

/// Asserts what the status line says of the cursor.
fn assert_at(window: &Window, line: usize, column: usize) {
    window.get_by_label(&format!("Line {line}, column {column}"));
}

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_ALT: Modifiers = Modifiers::COMMAND.plus(Modifiers::ALT);

/// Looks for `find` to put `replacement` in its place.
fn look_for(window: &mut Window, find: &str, replacement: &str) {
    press(window, CTRL, Key::F);
    for (field, text) in [("Find", find), ("Replace", replacement)] {
        window.get_by_role_and_label(Role::TextInput, field).focus();
        window.run();
        press(window, CTRL, Key::A);
        window.event(Event::Text(text.into()));
        window.run();
    }
}

fn button(window: &mut Window, label: &str) {
    window.get_by_role_and_label(Role::Button, label).click();
    window.run();
}

fn menu(window: &mut Window, title: &str, label: &str) {
    button(window, title);
    // Some have a button too, which is drawn before.
    window.get_all_by_role_and_label(Role::Button, label).last().unwrap().click();
    window.run();
}

fn choose(window: &mut Window, present: &str, choice: &str) {
    window
        .get_all_by_role(Role::ComboBox)
        .find(|node| node.value().as_deref() == Some(present))
        .unwrap()
        .click();
    window.run();
    click(window, choice);
}

/// Chooses the last with this name, in a list it may not be in sight in.
fn choose_far(window: &mut Window, present: &str, choice: &str) {
    let mut lists = window.get_all_by_role(Role::ComboBox);
    lists.find(|node| node.value().as_deref() == Some(present)).unwrap().click();
    drop(lists);
    window.run();
    window.get_all_by_label(choice).last().unwrap().click_accesskit();
    window.run();
}

/// Has the file dialogs answer `path`.
fn answer(window: &mut Window, path: &Path) {
    let path = path.to_path_buf();
    window.state_mut().ask = Box::new(move |_, _| vec![path.clone()]);
}

fn is_modified(window: &Window) -> bool {
    window.state().book().unwrap().is_modified()
}

#[test]
fn a_chapter_is_opened_changed_and_saved() {
    let sample = Sample::new("editar");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "x");
    assert!(is_modified(&window));
    assert_eq!(sample.text("a.xhtml"), "<p>a</p>");
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert!(!is_modified(&window));
    assert_eq!(
        (sample.text("a.xhtml"), sample.text("b.xhtml")),
        ("x<p>a</p>".into(), "<p>b</p>".into())
    );
}

#[test]
fn saving_under_another_name_leaves_the_first_file_alone() {
    let (sample, other) = (Sample::new("antes"), Sample::new("depois"));
    let mut window = window(Some(&sample.0));
    click(&mut window, "b.xhtml");
    write(&mut window, "y");
    answer(&mut window, &other.0);
    press(&mut window, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    assert_eq!(
        (sample.text("b.xhtml"), other.text("b.xhtml")),
        ("<p>b</p>".into(), "y<p>b</p>".into())
    );
    write(&mut window, "z");
    press(&mut window, Modifiers::COMMAND, Key::S);
    assert_eq!(
        (sample.text("b.xhtml"), other.text("b.xhtml")),
        ("<p>b</p>".into(), "zy<p>b</p>".into())
    );
}

#[test]
fn another_book_is_opened_over_changes_only_if_the_user_says_so() {
    let (sample, other) = (Sample::new("um"), Sample::new("dois"));
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "x");
    answer(&mut window, &other.0);
    for (button, modified) in [("Cancel", true), ("Don't Save", false)] {
        press(&mut window, Modifiers::COMMAND, Key::O);
        assert!(is_modified(&window));
        click(&mut window, button);
        assert_eq!(is_modified(&window), modified, "{button}");
    }
    assert_eq!(sample.text("a.xhtml"), "<p>a</p>");
    // The new book does not start with the files of the old one open.
    assert!(window.query_by_role(Role::MultilineTextInput).is_none());
}

#[test]
fn closing_the_window_asks_about_the_changes_first() {
    let sample = Sample::new("fechar");
    let mut window = window(Some(&sample.0));
    let close = |window: &mut Window| {
        let viewport = window.input_mut().viewports.entry(ViewportId::ROOT).or_default();
        viewport.events.push(ViewportEvent::Close);
        window.step();
        let viewport = window.input_mut().viewports.entry(ViewportId::ROOT).or_default();
        viewport.events.clear();
        let commands = &window.output().viewport_output[&ViewportId::ROOT].commands;
        let refused = commands.contains(&ViewportCommand::CancelClose);
        window.run();
        refused
    };
    assert!(!close(&mut window));
    click(&mut window, "a.xhtml");
    write(&mut window, "x");
    assert!(close(&mut window));
    click(&mut window, "Save");
    assert_eq!(sample.text("a.xhtml"), "x<p>a</p>");
    assert!(!close(&mut window));
}

#[test]
fn undoing_does_not_bring_back_the_text_of_an_earlier_book() {
    let sample = Sample::new("desfazer");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "x");
    press(&mut window, Modifiers::COMMAND, Key::S);
    answer(&mut window, &sample.0);
    press(&mut window, Modifiers::COMMAND, Key::O);
    click(&mut window, "a.xhtml");
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(window.state().book().unwrap().text("a.xhtml").unwrap(), "x<p>a</p>");
}

#[test]
fn a_file_that_is_no_book_is_refused_and_the_present_one_stays() {
    let sample = Sample::new("bom");
    let mut window = window(Some(&sample.0));
    answer(&mut window, Path::new("nao-existe.epub"));
    press(&mut window, Modifiers::COMMAND, Key::O);
    window.get_by_label_contains("Cannot open EPUB:");
    click(&mut window, "Close");
    assert!(window.query_by_label_contains("Cannot open EPUB:").is_none());
    assert!(window.state().book().unwrap().contains("a.xhtml"));
}

#[test]
fn the_dialog_is_asked_only_where_there_is_a_book_to_save() {
    let asked = Rc::new(RefCell::new(0));
    let mut window = window(None);
    let count = asked.clone();
    window.state_mut().ask = Box::new(move |_, _| {
        *count.borrow_mut() += 1;
        Vec::new()
    });
    press(&mut window, Modifiers::COMMAND | Modifiers::SHIFT, Key::S);
    press(&mut window, Modifiers::COMMAND, Key::S);
    press(&mut window, Modifiers::COMMAND, Key::W);
    assert_eq!(*asked.borrow(), 0);
    press(&mut window, Modifiers::COMMAND, Key::O);
    assert_eq!(*asked.borrow(), 1);
}

#[test]
fn tabs_are_closed_and_the_next_one_shows() {
    let sample = Sample::new("abas");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    click(&mut window, "b.xhtml");
    let text = |window: &Window| window.get_by_role(Role::MultilineTextInput).value();
    assert_eq!(text(&window).unwrap(), "<p>b</p>");
    press(&mut window, Modifiers::COMMAND, Key::W);
    assert_eq!(text(&window).unwrap(), "<p>a</p>");
    press(&mut window, Modifiers::COMMAND, Key::W);
    assert!(window.query_by_role(Role::MultilineTextInput).is_none());
}

#[test]
fn the_window_speaks_portuguese() {
    let mut window = window(None);
    window.state_mut().words = Words::new("pt-BR");
    window.run();
    click(&mut window, "Arquivo");
    window.get_by_label_contains("Salvar como...");
}

#[test]
fn the_keys_move_the_cursor_and_select() {
    let sample = Sample::with("teclas", "um dois\n\ntr\u{ea}s\n", "");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "");
    for (modifiers, key, line, column) in [
        (NONE, Key::End, 1, 8),
        (NONE, Key::ArrowDown, 2, 1),
        // The column is kept over a shorter line.
        (NONE, Key::ArrowDown, 3, 5),
        (NONE, Key::ArrowUp, 2, 1),
        (NONE, Key::ArrowUp, 1, 8),
        (Modifiers::CTRL | CTRL, Key::ArrowLeft, 1, 4),
        (NONE, Key::ArrowLeft, 1, 3),
        (CTRL, Key::End, 4, 1),
        (NONE, Key::ArrowDown, 4, 1),
        (NONE, Key::ArrowLeft, 3, 5),
        (SHIFT, Key::Home, 3, 1),
        (SHIFT, Key::ArrowUp, 2, 1),
    ] {
        press(&mut window, modifiers, key);
        assert_at(&window, line, column);
    }
    window.event(Event::Text("4".into()));
    window.run();
    assert_eq!(text(&window, "a.xhtml"), "um dois\n4\n");
    press(&mut window, NONE, Key::Enter);
    press(&mut window, NONE, Key::Backspace);
    press(&mut window, NONE, Key::Backspace);
    assert_eq!(text(&window, "a.xhtml"), "um dois\n\n");
    press(&mut window, CTRL, Key::ArrowUp);
    press(&mut window, NONE, Key::ArrowUp);
    press(&mut window, CTRL, Key::D);
    assert_eq!(text(&window, "a.xhtml"), "\n");
    for _ in 0..9 {
        press(&mut window, CTRL, Key::Z);
    }
    assert_eq!(text(&window, "a.xhtml"), "um dois\n\ntr\u{ea}s\n");
}

#[test]
fn a_long_line_breaks_and_the_cursor_goes_through_its_rows() {
    let line = "pe\u{e3}o ".repeat(4000);
    let sample = Sample::with("longa", &format!("{line}\nfim"), "");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "");
    press(&mut window, NONE, Key::End);
    let place = |window: &Window| {
        let label = window.get_by_label_contains("Line ").value().unwrap();
        let numbers: Vec<usize> =
            label.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
        (numbers[0], numbers[1])
    };
    let (line, row) = place(&window);
    assert!(line == 1 && (20..200).contains(&row), "{row}");
    // Before the space the row ends with.
    assert_eq!(row % 5, 0);
    press(&mut window, NONE, Key::ArrowDown);
    assert_eq!(place(&window), (1, 2 * row));
    press(&mut window, NONE, Key::Home);
    assert_eq!(place(&window), (1, row + 1));
    press(&mut window, CTRL, Key::End);
    assert_eq!(place(&window), (2, 4));
    press(&mut window, NONE, Key::ArrowUp);
    press(&mut window, NONE, Key::PageUp);
    let (line, column) = place(&window);
    assert!(line == 1 && (10_000..20_000).contains(&column), "{column}");
}

/// Presses the button at a place of the editor and lets it go at another.
fn point(window: &mut Window, from: Pos2, to: Pos2, times: usize) {
    let button = PointerButton::Primary;
    let press = |pos, pressed| {
        [Event::PointerMoved(pos), Event::PointerButton { pos, button, pressed, modifiers: NONE }]
    };
    for _ in 0..times {
        // In one frame, for each takes too long for a double click.
        window.input_mut().events.extend(press(from, true));
        if from != to {
            window.step();
            window.input_mut().events.push(Event::PointerMoved(from.lerp(to, 0.5)));
            window.step();
        }
        window.input_mut().events.extend(press(to, false));
    }
    window.run();
}

#[test]
fn the_mouse_puts_the_cursor_and_selects() {
    let sample = Sample::with("rato", "um dois tr\u{ea}s\nquatro\ncinco", "");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    let area = window.get_by_role(Role::MultilineTextInput).rect();
    let row = |row: f32, x: f32| area.left_top() + vec2(x, 7.0 + 15.0 * row);
    point(&mut window, row(1.0, 400.0), row(1.0, 400.0), 1);
    assert_at(&window, 2, 7);
    let typed = |window: &mut Window| {
        window.event(Event::Text("X".into()));
        window.run();
        let found = text(window, "a.xhtml");
        press(window, CTRL, Key::Z);
        found
    };
    // The second word, and the whole of the second line by its number.
    point(&mut window, row(0.0, 68.0), row(0.0, 68.0), 2);
    assert_eq!(typed(&mut window), "um X tr\u{ea}s\nquatro\ncinco");
    point(&mut window, row(1.0, 5.0), row(1.0, 5.0), 1);
    assert_eq!(typed(&mut window), "um dois tr\u{ea}s\nXcinco");
    point(&mut window, row(1.0, 5.0), row(0.0, 5.0), 1);
    assert_eq!(typed(&mut window), "Xcinco");
    point(&mut window, row(0.0, 400.0), row(2.0, 0.0), 1);
    assert_eq!(typed(&mut window), "um dois tr\u{ea}sXcinco");
}

#[test]
fn a_search_goes_through_the_chapters_in_reading_order() {
    let sample = Sample::with("busca", "<p>dama e Dama</p>", "<p>rei</p>\n<p>dama</p>");
    let mut window = window(Some(&sample.0));
    // With no file open, it begins at the first in the spine.
    look_for(&mut window, "dama", "");
    choose(&mut window, "Current File", "All HTML Files");
    for (line, column, active) in [(2, 8, "b"), (1, 8, "a"), (1, 15, "a"), (2, 8, "b")] {
        press(&mut window, CTRL, Key::G);
        assert_at(&window, line, column);
        let shown = window.get_by_role(Role::MultilineTextInput).value().unwrap();
        assert_eq!(shown.contains("rei"), active == "b");
    }
    window.get_by_label("The search began again.");
    press(&mut window, CTRL | SHIFT, Key::G);
    assert_at(&window, 1, 15);
    // Without going round, it stops.
    click(&mut window, "Wrap");
    press(&mut window, CTRL, Key::G);
    window.get_by_label("End of search");
    button(&mut window, "Count All");
    window.get_by_label("No matches found");
    click(&mut window, "Wrap");
    button(&mut window, "Count All");
    window.get_by_label("Matches found: 3");
}

#[test]
fn what_is_found_is_replaced_one_by_one_or_at_once() {
    let sample = Sample::with("troca", "e4 e5 d4", "e4");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    look_for(&mut window, r"([a-h])(\d)", r"\2\1");
    choose(&mut window, "Normal", "Regex");
    // Enter finds the first, and then replaces each and finds the next.
    window.get_by_role_and_label(Role::TextInput, "Replace").focus();
    window.run();
    press(&mut window, NONE, Key::Enter);
    assert_eq!(text(&window, "a.xhtml"), "e4 e5 d4");
    press(&mut window, NONE, Key::Enter);
    assert_eq!(text(&window, "a.xhtml"), "4e e5 d4");
    assert_at(&window, 1, 6);
    press(&mut window, CTRL, Key::R);
    assert_eq!(text(&window, "a.xhtml"), "4e 5e d4");
    choose(&mut window, "Current File", "All HTML Files");
    button(&mut window, "Replace All");
    window.get_by_label("Replacements made: 2");
    assert_eq!(
        (text(&window, "a.xhtml"), text(&window, "b.xhtml")),
        ("4e 5e 4d".into(), "4e".into())
    );
    // Even in a file that was not open, it can be undone.
    click(&mut window, "b.xhtml");
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, CTRL, Key::Z);
    assert_eq!(text(&window, "b.xhtml"), "e4");
}

#[test]
fn a_search_keeps_to_the_marked_text() {
    let sample = Sample::with("marca", "a\na\na\n", "");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "");
    press(&mut window, NONE, Key::ArrowDown);
    press(&mut window, SHIFT, Key::ArrowDown);
    press(&mut window, CTRL | SHIFT, Key::M);
    press(&mut window, NONE, Key::ArrowDown);
    look_for(&mut window, "a", "bb");
    button(&mut window, "Replace All");
    assert_eq!(text(&window, "a.xhtml"), "a\nbb\na\n");
    // The mark grew with what is in it.
    look_for(&mut window, "b\n", "c");
    button(&mut window, "Count All");
    window.get_by_label("Matches found: 1");
}

#[test]
fn a_wrong_expression_is_explained_and_changes_nothing() {
    let sample = Sample::with("errada", "a(b", "");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    look_for(&mut window, "a(", "x");
    choose(&mut window, "Normal", "Regex");
    window.get_by_label_contains("Parsing error");
    button(&mut window, "Replace All");
    assert!(!is_modified(&window));
    choose(&mut window, "Regex", "Case Sensitive");
    assert!(window.query_by_label_contains("Parsing error").is_none());
    button(&mut window, "Replace All");
    assert_eq!(text(&window, "a.xhtml"), "xb");
    press(&mut window, NONE, Key::Escape);
    assert!(window.query_by_role_and_label(Role::Button, "Replace All").is_none());
}

#[test]
fn a_line_is_gone_to_by_its_number() {
    let sample = Sample::with("linha", &"x\n".repeat(500), "");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    press(&mut window, CTRL, Key::Slash);
    window.event(Event::Text("321".into()));
    window.run();
    press(&mut window, NONE, Key::Enter);
    assert_at(&window, 321, 1);
    window.event(Event::Text("y".into()));
    window.run();
    assert_eq!(text(&window, "a.xhtml").lines().position(|line| line == "yx"), Some(320));
}

#[test]
fn a_menu_closes_when_the_keyboard_chooses_in_it() {
    let sample = Sample::new("menu");
    let mut window = window(Some(&sample.0));
    click(&mut window, "Search");
    window.get_by_label_contains("Find and Replace...").focus();
    window.run();
    press(&mut window, NONE, Key::Enter);
    window.get_by_role_and_label(Role::TextInput, "Find");
    assert!(window.query_by_label_contains("Find and Replace...").is_none());
}

/// Clicks a file of the Book Browser, not its tab, with some keys down.
fn pick(window: &mut Window, name: &str, modifiers: Modifiers) {
    let left = |node: &egui_kittest::Node| node.rect().left();
    let files = window.get_all_by_label(name);
    files
        .min_by(|one, other| left(one).total_cmp(&left(other)))
        .unwrap()
        .click_modifiers(modifiers);
    window.run();
}

/// Writes the answer to the question of a name, and accepts it.
fn name(window: &mut Window, label: &str, text: &str) {
    window.get_by_role_and_label(Role::TextInput, label).focus();
    window.run();
    press(window, CTRL, Key::A);
    window.event(Event::Text(text.into()));
    window.run();
    press(window, NONE, Key::Enter);
}

/// Chooses in the menu of the files.
fn command(window: &mut Window, label: &str) {
    choose_in(window, "Book", label);
}

/// Chooses in the menu of what is done to the whole book.
fn tool(window: &mut Window, label: &str) {
    if ["Index Editor...", "Add To Index Editor", "Create Index"].contains(&label) {
        click(window, "Tools");
        return choose_in(window, "Index", label);
    }
    choose_in(window, "Tools", label);
}

fn choose_in(window: &mut Window, menu: &str, label: &str) {
    click(window, menu);
    let entries: Vec<_> = window.get_all_by_role(Role::Button).collect();
    let starts = |node: &&egui_kittest::Node| {
        node.accesskit_node().label().is_some_and(|name| name.starts_with(label))
    };
    entries.iter().rfind(starts).unwrap().click();
    window.run();
}

fn spine(window: &Window) -> Vec<String> {
    window.state().book().unwrap().package().spine.clone()
}

#[test]
fn a_renamed_chapter_is_followed_by_links_tabs_and_what_was_typed() {
    let sample = Sample::with("renomear", "<a href='b.xhtml#x'>b</a>", "<a href='a.xhtml'>a</a>");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "novo");
    pick(&mut window, "b.xhtml", NONE);
    write(&mut window, "outro");
    press(&mut window, CTRL_ALT, Key::R);
    // The extension is not selected: only the name changes.
    window.event(Event::Text("fim".into()));
    window.run();
    press(&mut window, NONE, Key::Enter);
    assert!(window.query_by_label("b.xhtml").is_none());
    assert_eq!(text(&window, "a.xhtml"), "novo<a href='fim.xhtml#x'>b</a>");
    assert_eq!(text(&window, "fim.xhtml"), "outro<a href='a.xhtml'>a</a>");
    // Its tab is still the active one, with its text and what there is to undo.
    press(&mut window, CTRL, Key::Z);
    assert_eq!(text(&window, "fim.xhtml"), "<a href='a.xhtml'>a</a>");
    // The other was changed by the renaming, which is not to be undone.
    pick(&mut window, "a.xhtml", NONE);
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, CTRL, Key::Z);
    assert_eq!(text(&window, "a.xhtml"), "novo<a href='fim.xhtml#x'>b</a>");
    press(&mut window, CTRL, Key::S);
    assert_eq!(sample.text("a.xhtml"), "novo<a href='fim.xhtml#x'>b</a>");
    assert_eq!(Book::open(&sample.0).unwrap().package().spine, ["fim.xhtml", "a.xhtml"]);
}

#[test]
fn a_name_that_is_taken_is_explained_and_asked_again() {
    let sample = Sample::new("recusado");
    let mut window = window(Some(&sample.0));
    pick(&mut window, "a.xhtml", NONE);
    command(&mut window, "Rename");
    name(&mut window, "Name", "B");
    window.get_by_label_contains("already in use");
    assert!(!is_modified(&window));
    name(&mut window, "Name", "c");
    assert!(window.query_by_role_and_label(Role::TextInput, "Name").is_none());
    assert_eq!(spine(&window), ["b.xhtml", "c.xhtml"]);
}

#[test]
fn several_files_are_selected_named_and_moved_together() {
    let sample = Sample::with("varios", "<a href='b.xhtml'/>", "<link href='estilo.css'/>");
    let mut window = window(Some(&sample.0));
    pick(&mut window, "b.xhtml", NONE);
    pick(&mut window, "a.xhtml", SHIFT);
    // Only the first was opened.
    assert_eq!(
        window.get_by_role(Role::MultilineTextInput).value().unwrap(),
        "<link href='estilo.css'/>"
    );
    command(&mut window, "Rename");
    name(&mut window, "Name of the first, which numbers the others", "Parte01");
    assert_eq!(spine(&window), ["Parte01.xhtml", "Parte02.xhtml"]);
    command(&mut window, "Move...");
    name(&mut window, "Folder", "Texto");
    assert_eq!(spine(&window), ["Texto/Parte01.xhtml", "Texto/Parte02.xhtml"]);
    assert_eq!(text(&window, "Texto/Parte01.xhtml"), "<link href='../estilo.css'/>");
    assert_eq!(text(&window, "Texto/Parte02.xhtml"), "<a href='Parte01.xhtml'/>");
}

#[test]
fn a_file_is_deleted_only_once_that_is_confirmed() {
    let sample = Sample::with("excluir", "<a href='b.xhtml'/>", "<p>b</p>");
    let mut window = window(Some(&sample.0));
    pick(&mut window, "b.xhtml", NONE);
    press(&mut window, NONE, Key::Delete);
    // Who would be left with a link that leads nowhere is named.
    window.get_by_label_contains("still have links to them:\n    a.xhtml");
    button(&mut window, "Cancel");
    assert!(!is_modified(&window));
    pick(&mut window, "b.xhtml", NONE);
    press(&mut window, NONE, Key::Delete);
    button(&mut window, "Delete");
    assert_eq!(spine(&window), ["a.xhtml"]);
    assert!(window.query_by_role(Role::MultilineTextInput).is_none());
    // Now a.xhtml is selected, and it is the last.
    command(&mut window, "Delete");
    window.get_by_label_contains("You cannot remove all html files.");
}

#[test]
fn delete_in_the_editor_deletes_a_letter() {
    let sample = Sample::new("letra");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "");
    press(&mut window, NONE, Key::Delete);
    assert_eq!(text(&window, "a.xhtml"), "p>a</p>");
}

#[test]
fn the_reading_order_is_changed_by_the_mouse_and_by_the_menu() {
    let sample = Sample::new("ordem");
    let mut window = window(Some(&sample.0));
    let (from, to) = {
        let (from, to) = (window.get_by_label("b.xhtml"), window.get_by_label("a.xhtml"));
        (from.rect().center(), to.rect().center_bottom() - vec2(0.0, 2.0))
    };
    point(&mut window, from, to, 1);
    assert_eq!(spine(&window), ["a.xhtml", "b.xhtml"]);
    pick(&mut window, "b.xhtml", NONE);
    command(&mut window, "Move Up");
    assert_eq!(spine(&window), ["b.xhtml", "a.xhtml"]);
    pick(&mut window, "a.xhtml", CTRL);
    command(&mut window, "Sort");
    button(&mut window, "Sort");
    assert_eq!(spine(&window), ["a.xhtml", "b.xhtml"]);
    press(&mut window, CTRL, Key::S);
    assert_eq!(Book::open(&sample.0).unwrap().package().spine, ["a.xhtml", "b.xhtml"]);
}

#[test]
fn files_are_added_from_disk_and_blank() {
    let sample = Sample::new("adicionar");
    let folder = std::env::temp_dir().join(format!("studio-{}-disco", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("c.xhtml"), "<img src='f.png'/>").unwrap();
    std::fs::write(folder.join("f.png"), "1").unwrap();
    let mut window = window(Some(&sample.0));
    pick(&mut window, "b.xhtml", NONE);
    answer(&mut window, &folder.join("c.xhtml"));
    command(&mut window, "Add Existing Files...");
    assert_eq!(spine(&window), ["b.xhtml", "c.xhtml", "a.xhtml"]);
    assert_eq!(window.get_by_role(Role::MultilineTextInput).value().unwrap(), "<img src='f.png'/>");
    // The image came along. Another in its place is asked about.
    std::fs::write(folder.join("f.png"), "2").unwrap();
    answer(&mut window, &folder.join("f.png"));
    command(&mut window, "Add Existing Files...");
    button(&mut window, "Don't Replace");
    let image = |window: &Window| window.state().book().unwrap().bytes("f.png").unwrap();
    assert_eq!(*image(&window), *b"1");
    command(&mut window, "Add Existing Files...");
    button(&mut window, "Replace");
    assert_eq!(*image(&window), *b"2");
    std::fs::remove_dir_all(&folder).unwrap();
    pick(&mut window, "b.xhtml", NONE);
    command(&mut window, "Add Blank HTML File");
    assert_eq!(spine(&window)[1], "Section0001.xhtml");
    press(&mut window, CTRL | SHIFT, Key::Y);
    assert_eq!(spine(&window)[2], "Section0002.xhtml");
}

#[test]
fn a_group_opens_for_the_mouse_and_for_a_screen_reader() {
    let sample = Sample::new("grupo");
    let mut window = window(Some(&sample.0));
    let ask = |window: &mut Window, action| {
        let (target_node, target_tree) =
            window.get_by_label("Styles (1)").accesskit_node().locate();
        let request = ActionRequest { action, target_tree, target_node, data: None };
        window.event(Event::AccessKitActionRequest(request));
        window.run();
    };
    assert!(window.query_by_label("estilo.css").is_none());
    ask(&mut window, Action::Expand);
    window.get_by_label("estilo.css");
    ask(&mut window, Action::Collapse);
    assert!(window.query_by_label("estilo.css").is_none());
    click(&mut window, "Styles (1)");
    click(&mut window, "estilo.css");
    click(&mut window, "Book");
    window.get_by_role_and_label(Role::Button, "Move...");
    press(&mut window, NONE, Key::Escape);
    assert_eq!(window.get_by_role(Role::MultilineTextInput).value().unwrap(), "p{}");
}

#[test]
fn a_new_book_is_asked_for_its_path_when_saved() {
    let sample = Sample::new("novo");
    let target = sample.0.with_extension("outro.epub");
    let mut window = window(None);
    press(&mut window, CTRL, Key::N);
    assert_eq!(spine(&window)[0], "OEBPS/Text/Section0001.xhtml");
    write(&mut window, " ");
    window.state_mut().ask = Box::new(|_, _| Vec::new());
    press(&mut window, CTRL, Key::S);
    assert!(is_modified(&window));
    answer(&mut window, &target);
    press(&mut window, CTRL, Key::S);
    assert!(!is_modified(&window));
    let saved = Book::open(&target).unwrap();
    std::fs::remove_file(&target).unwrap();
    assert_eq!((saved.problem(), saved.package().is_epub3()), (None, true));
}

#[test]
fn a_search_keeps_to_the_selected_files() {
    let sample = Sample::with("escolhidos", "um um", "um");
    let mut window = window(Some(&sample.0));
    pick(&mut window, "b.xhtml", NONE);
    pick(&mut window, "a.xhtml", NONE);
    look_for(&mut window, "um", "dois");
    choose(&mut window, "Current File", "Selected HTML Files");
    button(&mut window, "Count All");
    window.get_by_label("Matches found: 2");
    pick(&mut window, "b.xhtml", CTRL);
    button(&mut window, "Count All");
    window.get_by_label("Matches found: 3");
    // Going from one to the other does not change what is selected.
    button(&mut window, "Find Next");
    button(&mut window, "Find Next");
    button(&mut window, "Find Next");
    button(&mut window, "Count All");
    window.get_by_label("Matches found: 3");
}

/// A window with a new book whose first chapter has this body.
fn new_book(body: &str) -> Window {
    let mut window = window(None);
    press(&mut window, CTRL, Key::N);
    fill(&mut window, body);
    window
}

const FIRST: &str = "OEBPS/Text/Section0001.xhtml";
const SECOND: &str = "OEBPS/Text/Section0002.xhtml";

/// Has the open file be a chapter with this body.
fn fill(window: &mut Window, body: &str) {
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(window, CTRL, Key::A);
    let page = "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title></title></head><body>";
    window.event(Event::Text(format!("{page}{body}</body></html>")));
    window.run();
}

/// Writes over a field that has this name, the `place`th of them.
fn set(window: &mut Window, label: &str, place: usize, text: &str) {
    let fields = window.get_all_by_role_and_label(Role::TextInput, label);
    fields.into_iter().nth(place).unwrap().focus();
    window.run();
    press(window, CTRL, Key::A);
    window.event(Event::Text(text.into()));
    window.run();
}

/// The entries of the table of contents, with a dot for each level they are
/// under.
fn contents(window: &Window) -> Vec<String> {
    fn say(entries: &[studio_book::contents::Entry], under: &str, said: &mut Vec<String>) {
        for entry in entries {
            said.push(format!("{under}{}", entry.title));
            say(&entry.children, &format!("{under}."), said);
        }
    }
    let mut said = Vec::new();
    say(&window.state().book().unwrap().contents(), "", &mut said);
    said
}

#[test]
fn the_contents_are_made_of_the_headings_the_user_wants() {
    let mut window = new_book("<h1>Um</h1><h2>Dois</h2><h3>Tr\u{ea}s</h3>");
    press(&mut window, CTRL, Key::T);
    choose(&mut window, "Up to level 3", "Up to level 2");
    set(&mut window, "TOC Entry", 1, "Segundo");
    button(&mut window, "OK");
    assert_eq!(contents(&window), ["Um", ".Segundo"]);
    window.get_by_label("Table Of Contents generated.");
    assert!(text(&window, FIRST).contains("title=\"Segundo\""));
    // The editor has the chapter as it is now.
    let shown = window.get_by_role(Role::MultilineTextInput).value().unwrap();
    assert_eq!(shown, text(&window, FIRST));
}

#[test]
fn the_contents_are_edited_entry_by_entry() {
    let mut window = new_book("<h1>Um</h1><h1 id='x'>Dois</h1>");
    press(&mut window, CTRL, Key::T);
    button(&mut window, "OK");
    tool(&mut window, "Edit Table Of Contents...");
    button(&mut window, "Dois");
    button(&mut window, "Move Right");
    button(&mut window, "Add Below");
    set(&mut window, "TOC Entry", 0, "Outro");
    choose_far(&mut window, "", "Section0001.xhtml");
    choose(&mut window, "(top of the file)", "x");
    button(&mut window, "OK");
    assert_eq!(contents(&window), ["Um", ".Dois", ".Outro"]);
    let entries = window.state().book().unwrap().contents();
    let target = entries[0].children[1].target.clone().unwrap();
    assert_eq!((target.path.as_str(), target.id.as_str()), (FIRST, "x"));
    // Nothing is done when the user gives up.
    tool(&mut window, "Edit Table Of Contents...");
    button(&mut window, "Delete");
    button(&mut window, "Cancel");
    assert_eq!(contents(&window).len(), 3);
}

#[test]
fn the_metadata_are_changed_in_their_dialog() {
    let mut window = new_book("<p>a</p>");
    press(&mut window, NONE, Key::F8);
    set(&mut window, "Title", 0, "Meu sistema");
    click(&mut window, "Add Metadata");
    click(&mut window, "Author");
    set(&mut window, "Creator", 0, "Nimzowitsch");
    choose_far(&mut window, "Author", "Translator");
    click(&mut window, "Add Property");
    click(&mut window, "File As");
    set(&mut window, "File As", 0, "N");
    button(&mut window, "OK");
    let entries = window.state().book().unwrap().metadata().unwrap();
    let of = |name: &str| entries.iter().find(|entry| entry.name == name).unwrap();
    assert_eq!(of("dc:title").value, "Meu sistema");
    let author = of("dc:creator");
    let details: Vec<_> =
        author.details.iter().map(|it| (it.name.as_str(), it.value.as_str())).collect();
    assert_eq!(author.value, "Nimzowitsch");
    assert!(details[0].0 == "id" && author.details.len() == 4);
    assert_eq!(details[1..], [("role", "trl"), ("scheme", "marc:relators"), ("file-as", "N")]);
    window.get_by_label("Metadata edited.");
}

#[test]
fn a_chapter_is_cut_at_the_cursor_and_put_together_again() {
    let mut window = new_book("<p>um</p><p>dois</p>");
    let whole = text(&window, FIRST);
    look_for(&mut window, "<p>dois", "");
    press(&mut window, CTRL, Key::G);
    press(&mut window, NONE, Key::Escape);
    press(&mut window, NONE, Key::ArrowLeft);
    press(&mut window, CTRL, Key::Enter);
    assert_eq!(spine(&window)[..2], [FIRST, SECOND]);
    assert!(text(&window, FIRST).contains("<p>um</p>") && !text(&window, FIRST).contains("dois"));
    let shown = window.get_by_role(Role::MultilineTextInput).value().unwrap();
    assert!(shown.contains("<p>dois</p>") && !shown.contains("um"));
    press(&mut window, CTRL, Key::M);
    assert_eq!(spine(&window).len(), 3);
    button(&mut window, "Merge");
    assert_eq!(spine(&window).len(), 2);
    // What a link to the second chapter now leads to is the only thing new.
    let squeezed =
        |text: &str| text.replace(" id=\"section1\"", "").split_whitespace().collect::<String>();
    assert_eq!(squeezed(&text(&window, FIRST)), squeezed(&whole));
    // It has nothing before it to be put with.
    press(&mut window, CTRL, Key::M);
    window.get_by_label_contains("there is no previous resource");
}

#[test]
fn a_chapter_is_cut_at_its_markers() {
    let mut window = new_book("<p>um</p><p>dois</p>");
    press(&mut window, NONE, Key::F6);
    window.get_by_label("There are no split markers in the chapters.");
    button(&mut window, "Close");
    look_for(&mut window, "<p>dois", "");
    press(&mut window, CTRL, Key::G);
    press(&mut window, NONE, Key::Escape);
    press(&mut window, NONE, Key::ArrowLeft);
    press(&mut window, CTRL | SHIFT, Key::Enter);
    assert!(text(&window, FIRST).contains("<hr class=\"sigil_split_marker\" /><p>dois"));
    press(&mut window, NONE, Key::F6);
    window.get_by_label("Files added: 1");
    assert!(text(&window, SECOND).contains("<p>dois</p>"));
    assert!(!text(&window, SECOND).contains("sigil_split_marker"));
}

#[test]
fn the_index_has_what_is_marked_and_what_is_looked_for() {
    let mut window = new_book("<p>torre e bispo</p>");
    tool(&mut window, "Create Index");
    window.get_by_label_contains("No text of the book");
    button(&mut window, "Close");
    look_for(&mut window, "torre", "");
    press(&mut window, CTRL, Key::G);
    press(&mut window, NONE, Key::Escape);
    press(&mut window, CTRL | SHIFT, Key::X);
    window.event(Event::Text("Pe\u{e7}as/Torre".into()));
    window.run();
    button(&mut window, "OK");
    assert!(text(&window, FIRST).contains("title=\"Pe\u{e7}as/Torre\">torre</a> e bispo"));
    press(&mut window, CTRL_ALT, Key::I);
    button(&mut window, "Add Entry");
    set(&mut window, "Text to Include", 0, "bisp(");
    button(&mut window, "OK");
    window.get_by_label_contains("Error in the regular expression");
    set(&mut window, "Text to Include", 0, "bisp.");
    button(&mut window, "OK");
    tool(&mut window, "Create Index");
    let made = window.get_by_role(Role::MultilineTextInput).value().unwrap();
    assert!(made.contains("Torre") && made.contains("bisp."), "{made}");
    // Another is made only once that is confirmed.
    tool(&mut window, "Create Index");
    button(&mut window, "Replace");
    assert_eq!(spine(&window).len(), 3);
}

#[test]
fn a_file_is_told_what_it_is() {
    let mut window = new_book("<p>a</p>");
    pick(&mut window, "Section0001.xhtml", NONE);
    command(&mut window, "Add Semantics...");
    window.get_by_role_and_label(Role::RadioButton, "Bibliography").click();
    window.run();
    button(&mut window, "OK");
    let meaning = |window: &Window| window.state().book().unwrap().meaning_of(FIRST);
    assert_eq!(meaning(&window).as_deref(), Some("bibliography"));
    command(&mut window, "Add Semantics...");
    window.get_by_role_and_label(Role::RadioButton, "None").click();
    window.run();
    button(&mut window, "OK");
    assert_eq!(meaning(&window), None);
}

#[test]
fn a_cover_is_made_of_an_image_on_disk() {
    let mut window = new_book("<p>a</p>");
    let file = std::env::temp_dir().join(format!("studio-{}-capa.png", std::process::id()));
    image::RgbImage::new(30, 40).save(&file).unwrap();
    tool(&mut window, "Add Cover...");
    button(&mut window, "OK");
    window.get_by_label("Choose an image first.");
    answer(&mut window, &file);
    button(&mut window, "Other File...");
    std::fs::remove_file(&file).unwrap();
    window.get_by_label("30 \u{d7} 40");
    button(&mut window, "OK");
    let book = window.state().book().unwrap();
    assert!(book.cover_image().unwrap().ends_with("capa.png"));
    let page = spine(&window)[0].clone();
    assert!(page.ends_with("cover.xhtml") && text(&window, &page).contains("0 0 30 40"));
}

#[test]
fn a_book_that_was_saved_shows_its_new_date() {
    let sample = Sample::new("data");
    let mut window = window(None);
    press(&mut window, CTRL, Key::N);
    click(&mut window, "Misc (2)");
    click(&mut window, "content.opf");
    write(&mut window, " ");
    answer(&mut window, &sample.0);
    press(&mut window, CTRL, Key::S);
    let shown = window.get_by_role(Role::MultilineTextInput).value().unwrap();
    assert_eq!(shown, sample.text("OEBPS/content.opf"));
    assert!(!is_modified(&window));
}
