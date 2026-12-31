//! The book and the files of games in another language.

use super::chess::{Scrap, chess, has, settle, tap, wait};
use super::ollama::Ollama;
use super::*;

const CHAPTER: &str = "<html><body><p>White plays <b>Nf3</b> and wins.</p></body></html>";

/// A window with a book of two chapters, which asks this Ollama.
fn translating(book: Option<&Path>, ollama: &Ollama) -> Window {
    let mut window = window(book);
    window.state_mut().set_user_folder(&ollama.folder);
    window
}

fn open_file(window: &mut Window, name: &str) {
    window.get_all_by_label(name).last().unwrap().click_accesskit();
    settle(window);
}

fn put(window: &mut Window, path: &str, text: &str) {
    open_file(window, path);
    window.get_by_role(Role::MultilineTextInput).focus();
    settle(window);
    window.key_press_modifiers(CTRL, Key::A);
    window.event(Event::Text(text.into()));
    settle(window);
}

/// Opens the question and waits for the services.
fn ask(window: &mut Window, command: &str) {
    chess(window, command);
    wait(window, "the services", |window| {
        let mut lists = window.query_all_by_role(Role::ComboBox);
        lists.any(|list| list.value().is_some_and(|value| value.starts_with("Ollama")))
    });
}

/// Until this is there, however much the window still moves.
fn wait_moving(window: &mut Window, what: &str) {
    for _ in 0..100 {
        if has(window, what) {
            return;
        }
        window.step();
    }
    panic!("never came: {what}");
}

fn reports(folder: &Path) -> Vec<String> {
    let files = std::fs::read_dir(folder.join("reports")).into_iter().flatten().flatten();
    files.map(|file| std::fs::read_to_string(file.path()).unwrap()).collect()
}

#[test]
fn a_book_is_translated_and_each_chapter_can_be_undone() {
    let (sample, ollama) = (Sample::new("traduzir"), Ollama::new("janela-livro", 9));
    let mut window = translating(Some(&sample.0), &ollama);
    put(&mut window, "a.xhtml", CHAPTER);
    ask(&mut window, "Translate Book...");
    assert!(has(&window, "Change the letters of the pieces in the prose (Nf3 to Cf3)"));
    tap(&mut window, "Translate");
    wait(&mut window, "the end", |window| has(window, "Different texts:"));
    assert!(has(&window, "Book translated in memory. Save it to keep the translation."));
    let new = text(&window, "a.xhtml");
    assert!(new.contains("PT White plays <b>Cf3</b> and wins."), "{new}");
    assert!(is_modified(&window));
    let reports = reports(&ollama.folder);
    assert!(reports.len() == 1 && reports[0].contains("Blocos"), "{reports:?}");
    tap(&mut window, "Close");
    open_file(&mut window, "a.xhtml");
    window.get_by_role(Role::MultilineTextInput).focus();
    settle(&mut window);
    window.key_press_modifiers(CTRL, Key::Z);
    settle(&mut window);
    assert_eq!(text(&window, "a.xhtml"), CHAPTER);
}

#[test]
fn a_service_that_stops_leaves_the_question_open_and_the_book_as_it_was() {
    let (sample, ollama) = (Sample::new("traduzir-parado"), Ollama::new("janela-parado", 1));
    let mut window = translating(Some(&sample.0), &ollama);
    let many: String = (0..5).map(|index| format!("<p>Text number {index} of it</p>")).collect();
    let many = format!("<html><body>{many}</body></html>");
    put(&mut window, "a.xhtml", &many);
    ask(&mut window, "Translate Book...");
    tap(&mut window, "Translate");
    wait(&mut window, "the reason", |window| has(window, "the book was not changed"));
    assert_eq!(text(&window, "a.xhtml"), many);
    // It can be asked for again, or given up.
    window.get_by_role_and_label(Role::Button, "Translate");
    tap(&mut window, "Cancel");
    assert!(!has(&window, "Translate from:"));
}

#[test]
fn a_translation_given_up_in_the_middle_changes_nothing() {
    let (sample, ollama) = (Sample::new("traduzir-cancelar"), Ollama::new("janela-cancelar", 9));
    let mut window = translating(Some(&sample.0), &ollama);
    let slow = "<html><body><p>First text</p><p>Slowly now</p></body></html>";
    put(&mut window, "a.xhtml", slow);
    ask(&mut window, "Translate Book...");
    window.get_by_role_and_label(Role::Button, "Translate").click();
    wait_moving(&mut window, "Cancel changes nothing.");
    // The dialog is of another height now, and finds its place.
    (0..4).for_each(|_| window.step());
    window.get_by_role_and_label(Role::Button, "Cancel").click();
    settle(&mut window);
    assert!(!has(&window, "Cancel changes nothing."));
    // Longer than the answer takes to come.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    settle(&mut window);
    assert_eq!(text(&window, "a.xhtml"), slow);
    assert!(!has(&window, "Different texts:") && reports(&ollama.folder).is_empty());
}

#[test]
fn a_file_of_games_is_translated_into_another() {
    let ollama = Ollama::new("janela-pgn", 9);
    let pgn = Scrap::new("traduzir.pgn", b"[White \"Ana\"]\n\n1. e4 {Good move} e5 *\n");
    let new = ollama.folder.join("novo.pgn");
    let mut window = translating(None, &ollama);
    answer(&mut window, &pgn.0);
    ask(&mut window, "Translate PGN...");
    wait(&mut window, "the games", |window| has(window, "Games: 1"));
    // There is no book whose prose has letters to change.
    assert!(!has(&window, "Change the letters"));
    answer(&mut window, &new);
    tap(&mut window, "Translate");
    wait(&mut window, "the end", |window| has(window, "Translated games saved to"));
    let text = std::fs::read_to_string(&new).unwrap();
    assert!(text.contains("PT Good move") && text.contains("[White \"Ana\"]"), "{text}");
    let report = std::fs::read_to_string(new.with_extension("qa.txt")).unwrap();
    assert!(report.contains("Comentários"), "{report}");
    assert!(window.state().book().is_none());
}

#[test]
fn what_could_not_be_read_of_the_games_is_told_before() {
    let ollama = Ollama::new("janela-perdas", 9);
    let pgn = Scrap::new("perdas.pgn", b"1. e4 {Good} e5 2. Zz9 {Lost} *\n");
    let mut window = translating(None, &ollama);
    answer(&mut window, &pgn.0);
    ask(&mut window, "Translate PGN...");
    wait(&mut window, "the warning", |window| has(window, "could not be read, and will not be"));
    // Without a place to save it in, nothing is lost.
    window.state_mut().ask = Box::new(|_, _| Vec::new());
    tap(&mut window, "Translate");
    wait(&mut window, "the refusal", |window| has(window, "Nothing was saved."));
}
