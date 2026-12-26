//! The window as its user works it, without a real one.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use chessbook_studio::{Studio, lang::Words};
use eframe::egui::{
    Event, Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId, accesskit::Role,
};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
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
        let path = std::env::temp_dir().join(format!("studio-{}-{name}.epub", std::process::id()));
        let files = [
            ("mimetype", "application/epub+zip"),
            ("livro.opf", OPF),
            ("a.xhtml", "<p>a</p>"),
            ("b.xhtml", "<p>b</p>"),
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

type Window = Harness<'static, Studio>;

fn window(book: Option<&Path>) -> Window {
    let mut studio = Studio::default();
    studio.words = Words::default();
    if let Some(book) = book {
        studio.open(book);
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

/// Has the file dialogs answer `path`.
fn answer(window: &mut Window, path: &Path) {
    let path = path.to_path_buf();
    window.state_mut().ask = Box::new(move |_, _| Some(path.clone()));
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
        None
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
