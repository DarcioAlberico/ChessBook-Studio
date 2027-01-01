//! The book and the files of games in another language.

use super::chess::{Scrap, chess, has, settle, tap, wait};
use super::ollama::Ollama;
use super::*;
use sigil_chess::json::{Get, Value, json};
use sigil_chess::translate::protect::encode_header;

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

/// Opens the glossary from the translation and waits for it.
fn open_glossary(window: &mut Window) {
    tap(window, "Keys and glossary");
    wait(window, "the glossary", |window| has(window, "Your words: "));
}

fn write_in(window: &mut Window, label: &str, text: &str) {
    write_over(window, Role::TextInput, label, text);
}

/// Nobody who looks on is to read it.
fn write_key(window: &mut Window, text: &str) {
    write_over(window, Role::PasswordInput, "DeepL key:", text);
}

fn write_over(window: &mut Window, role: Role, label: &str, text: &str) {
    window.get_all_by_role_and_label(role, label).next().unwrap().focus();
    settle(window);
    window.key_press_modifiers(CTRL, Key::A);
    window.event(Event::Text(text.into()));
    settle(window);
}

#[test]
fn a_word_of_the_user_is_in_the_next_translation() {
    let (sample, ollama) = (Sample::new("glossario"), Ollama::new("janela-glossario", 1));
    let glossary = ollama.folder.join("glossary.txt");
    std::fs::write(&glossary, "# meu\nescopo = 'pt'\nrules = [\n    ('rook', 'torre'),\n]\n")
        .unwrap();
    let mut window = translating(Some(&sample.0), &ollama);
    put(&mut window, "a.xhtml", CHAPTER);
    ask(&mut window, "Translate Book...");
    tap(&mut window, "Translate");
    wait(&mut window, "the end", |window| has(window, "Different texts:"));
    tap(&mut window, "Close");
    put(&mut window, "a.xhtml", CHAPTER);

    ask(&mut window, "Translate Book...");
    open_glossary(&mut window);
    tap(&mut window, "Add Word");
    assert!(has(&window, "Your words: 2"));
    // The new one has the keyboard already.
    window.event(Event::Text("wins".into()));
    settle(&mut window);
    write_in(&mut window, "Replace by", "vence");
    tap(&mut window, "Save");
    let new = std::fs::read_to_string(&glossary).unwrap();
    let own = "    ('rook', 'torre'),\n    ('wins', 'vence', 'automatic'),\n]\n";
    assert_eq!(new, format!("# meu\nescopo = 'pt'\nrules = [\n{own}"));

    // It is back at the question, and the service has no answer left: the
    // translation is the one in the memory, with the new word.
    wait(&mut window, "the question", |window| has(window, "Translate from:"));
    ask_again(&mut window);
    tap(&mut window, "Translate");
    wait(&mut window, "the end", |window| has(window, "Different texts:"));
    let new = text(&window, "a.xhtml");
    assert!(new.contains("PT White plays <b>Cf3</b> and vence."), "{new}");
}

/// Waits for the services, once the question is open again.
fn ask_again(window: &mut Window) {
    wait(window, "the services", |window| {
        let mut lists = window.query_all_by_role(Role::ComboBox);
        lists.any(|list| list.value().is_some_and(|value| value.starts_with("Ollama")))
    });
}

#[test]
fn a_word_can_be_taken_out_and_the_rest_of_the_file_stays() {
    let ollama = Ollama::new("janela-tirar", 0);
    let glossary = ollama.folder.join("glossary.txt");
    let own = "# meu\nrules = [\n    ('rook', 'torre'),  # a torre\n    ('pawn', 'peão'),\n]\n";
    std::fs::write(&glossary, own).unwrap();
    let mut window = translating(None, &ollama);
    chess(&mut window, "Glossary and Keys...");
    assert!(has(&window, "Your words: 2"));
    // Those of the program are only to be seen.
    tap_check(&mut window, "Show the words of the program too");
    write_in(&mut window, "Filter", "knight");
    assert!(has(&window, "knight") && window.query_by_label("Remove").is_none());
    write_in(&mut window, "Filter", "rook");
    tap(&mut window, "Remove");
    assert!(has(&window, "Your words: 1"));
    tap(&mut window, "Cancel");
    assert_eq!(std::fs::read_to_string(&glossary).unwrap(), own);

    chess(&mut window, "Glossary and Keys...");
    write_in(&mut window, "Filter", "rook");
    tap(&mut window, "Remove");
    tap(&mut window, "Save");
    assert!(has(&window, "Glossary and keys saved."));
    let new = std::fs::read_to_string(&glossary).unwrap();
    assert_eq!(new, "# meu\nrules = [\n    ('pawn', 'peão'),\n]\n");
}

fn tap_check(window: &mut Window, label: &str) {
    window.get_by_role_and_label(Role::CheckBox, label).click();
    settle(window);
}

#[test]
fn a_key_is_kept_with_the_other_settings() {
    let ollama = Ollama::new("janela-chaves", 0);
    let settings = ollama.folder.join("translator.json");
    let was = std::fs::read_to_string(&settings).unwrap();
    std::fs::write(&settings, was.replacen('{', "{\"outra\": [1], ", 1)).unwrap();
    let mut window = translating(None, &ollama);
    chess(&mut window, "Glossary and Keys...");
    tap(&mut window, "Translation services");
    write_key(&mut window, " abc:fx ");
    tap(&mut window, "Save");
    let new: Value = std::fs::read_to_string(&settings).unwrap().parse().unwrap();
    assert_eq!((new.text("deepl_key"), new.text("provider")), ("abc:fx".into(), "ollama".into()));
    assert_eq!(new["outra"], json!([1]));
    assert_eq!(new["ollama"]["model"], "teste");
    assert!(new.get("google_cloud_key").is_none(), "{new}");

    // What another program writes meanwhile is not lost.
    chess(&mut window, "Glossary and Keys...");
    tap(&mut window, "Translation services");
    write_key(&mut window, "outra");
    std::fs::write(&settings, "{\"deepl_key\": \"dela\"}").unwrap();
    tap(&mut window, "Save");
    assert!(has(&window, "Another program changed"));
    assert!(std::fs::read_to_string(&settings).unwrap().contains("dela"));
    tap(&mut window, "Cancel");
}

#[test]
fn a_glossary_with_a_mistake_is_left_as_it_is() {
    let ollama = Ollama::new("janela-erro", 0);
    let glossary = ollama.folder.join("glossary.txt");
    std::fs::write(&glossary, "rules = [\n('a' 3),\n]\n").unwrap();
    let mut window = translating(None, &ollama);
    chess(&mut window, "Glossary and Keys...");
    assert!(has(&window, "This file could not be read, and is left as it is:"));
    assert!(has(&window, "glossary, line 2: expected a text"));
    tap(&mut window, "Translation services");
    write_in(&mut window, "Model of Ollama:", "outro");
    tap(&mut window, "Save");
    let settings = std::fs::read_to_string(ollama.folder.join("translator.json")).unwrap();
    assert!(settings.contains("\"outro\""), "{settings}");
    assert_eq!(std::fs::read_to_string(&glossary).unwrap(), "rules = [\n('a' 3),\n]\n");
}

/// Does this list, and gives its log.
fn do_list(window: &mut Window, folder: &Path, lines: &str) -> String {
    std::fs::write(folder.join("automateLista.txt"), lines).unwrap();
    tap(window, "Automation");
    tap(window, "Lista");
    wait(window, "the log", |window| has(window, "Automate Log"));
    let log = window.get_by_role_and_label(Role::MultilineTextInput, "Automate Log");
    let log = log.value().unwrap();
    // It finds its place only once it knows how high it is.
    settle(window);
    tap(window, "Close");
    assert!(!has(window, "Automate Log"));
    log
}

#[test]
fn a_list_translates_the_book_with_nobody_to_ask() {
    let (sample, ollama) = (Sample::new("traduzir-lista"), Ollama::new("lista-livro", 9));
    let mut window = translating(Some(&sample.0), &ollama);
    put(&mut window, "a.xhtml", CHAPTER);
    // The service is the one of the settings.
    let log = do_list(&mut window, &ollama.folder, "ChessTranslateBook EN pt\nSave\n");
    assert!(log.contains("Different texts:") && log.ends_with("List Completed"), "{log}");
    assert!(sample.text("a.xhtml").contains("PT White plays <b>Cf3</b> and wins."));
    assert!(!is_modified(&window) && reports(&ollama.folder).len() == 1);
    // What a list says is not what the user chose the last time.
    let log = do_list(&mut window, &ollama.folder, "TranslateBook\nSave\n");
    assert!(log.contains("Say from which language into which") && !log.contains("Save"), "{log}");
}

#[test]
fn a_list_goes_to_no_other_service_and_says_what_is_missing() {
    let (sample, ollama) = (Sample::new("traduzir-errada"), Ollama::new("lista-errada", 0));
    let mut window = translating(Some(&sample.0), &ollama);
    put(&mut window, "a.xhtml", CHAPTER);
    for (line, reason) in [
        ("ChessTranslateBook en pt deepl", "The service deepl cannot be used now."),
        ("ChessTranslateBook en", "as in: ChessTranslateBook en pt"),
        ("ChessTranslateBook en auto", "as in: ChessTranslateBook en pt"),
        ("ChessTranslateBook [en pt]", "as in: ChessTranslateBook en pt"),
        ("ChessTranslateBook pt pt", "Choose two different languages."),
        // Every text failed.
        ("ChessTranslateBook en pt ollama", "Could not translate:"),
    ] {
        let log = do_list(&mut window, &ollama.folder, &format!("{line}\nSave\n"));
        assert!(log.contains(reason) && log.ends_with("List Failed"), "{line}: {log}");
        assert!(!has(&window, "Translate from:") && is_modified(&window), "{line}");
    }
    std::fs::write(ollama.folder.join("translator.json"), "[quebrado").unwrap();
    let log = do_list(&mut window, &ollama.folder, "ChessTranslateBook en pt\n");
    assert!(log.contains("The settings of the services could not be read"), "{log}");
    assert_eq!(text(&window, "a.xhtml"), CHAPTER);
}

#[test]
fn a_translation_of_a_list_can_be_cancelled() {
    let (sample, ollama) = (Sample::new("traduzir-desiste"), Ollama::new("lista-desiste", 9));
    let mut window = translating(Some(&sample.0), &ollama);
    let slow = "<html><body><p>First text</p><p>Slowly now</p></body></html>";
    put(&mut window, "a.xhtml", slow);
    std::fs::write(ollama.folder.join("automateLista.txt"), "ChessTranslateBook en pt\n").unwrap();
    tap(&mut window, "Automation");
    window.get_by_label("Lista").click();
    wait_moving(&mut window, "Cancel changes nothing.");
    (0..4).for_each(|_| window.step());
    window.get_by_role_and_label(Role::Button, "Cancel").click();
    wait(&mut window, "the log", |window| has(window, "Automate Log"));
    let log = window.get_by_role_and_label(Role::MultilineTextInput, "Automate Log");
    assert!(log.value().unwrap().contains("The translation was cancelled."));
    assert_eq!(text(&window, "a.xhtml"), slow);
}

#[test]
fn a_diagram_takes_the_place_of_each_mark() {
    let (sample, folder) = (Sample::new("marcas"), Folder::new("marcas-user"));
    let mut window = window(Some(&sample.0));
    window.state_mut().set_user_folder(&folder.0);
    let kings = "4k3/8/8/8/8/8/8/4K3 w - - 0 1";
    let marked =
        format!("<html><body><p>um [[FEN: {kings}]] dois</p><p>[[fen: nada]]</p></body></html>");
    put(&mut window, "a.xhtml", &marked);
    put(&mut window, "b.xhtml", &marked.replace("um ", ""));
    chess(&mut window, "Put Diagrams in [[FEN: ...]] Marks");
    assert!(has(&window, "Diagrams put in place: 2"));
    assert!(has(&window, "were left as they are:\nnada\nnada"));
    tap(&mut window, "Close");
    let new = text(&window, "b.xhtml");
    assert!(new.starts_with("<html><body><figure class=\"cb-diagram\""), "{new}");
    assert!(new.contains(kings) && new.ends_with("<p> dois</p><p>[[fen: nada]]</p></body></html>"));
    // The two chapters share the drawing, and it is where they look for it.
    let book = window.state().book().unwrap();
    let drawings: Vec<&str> = book.paths().filter(|path| path.contains("dg_")).collect();
    let [drawing] = drawings.as_slice() else { panic!("{drawings:?}") };
    assert!(new.contains(&format!("src=\"{drawing}\"")), "{drawing}: {new}");

    let log = do_list(&mut window, &folder.0, "InsertDiagram\nChessValidate\nSave\n");
    assert!(log.contains("Diagrams put in place: 0") && log.contains("nada\nnada"), "{log}");
    put(&mut window, "a.xhtml", CHAPTER);
    put(&mut window, "b.xhtml", CHAPTER);
    let log = do_list(&mut window, &folder.0, "ChessInsertDiagrams\n");
    assert!(log.contains("There is no [[FEN: ...]] mark"), "{log}");
}

#[test]
fn a_translated_book_without_its_games_is_repaired() {
    let (sample, folder) = (Sample::new("recuperar"), Folder::new("recuperar-user"));
    let mut window = window(Some(&sample.0));
    window.state_mut().set_user_folder(&folder.0);
    let game = |fen: &str| {
        format!(
            "<html><body><section class=\"cb-game\"><header><p class=\"cb-player cb-white\">\
             <span class=\"cb-name\">{}</span></p></header><p data-fen=\"{fen}\">Lances</p>\
             </section></body></html>",
            encode_header("Ana & Bia")
        )
    };
    let kings = "4k3/8/8/8/8/8/8/4K3 w - - 0 1";
    put(&mut window, "a.xhtml", &game(kings));
    // This one is without a position that can be read.
    put(&mut window, "b.xhtml", &game("nada"));
    chess(&mut window, "Rebuild Book from PGN");
    assert!(has(&window, "Values of the headers: 2, diagrams: 1."));
    let (first, second) = (text(&window, "a.xhtml"), text(&window, "b.xhtml"));
    assert!(first.contains("<span class=\"cb-name\">Ana &amp; Bia</span>"), "{first}");
    assert!(second.contains("Ana &amp; Bia") && !second.contains("<figure"), "{second}");
    assert!(first.contains("</header>\n<figure class=\"cb-diagram\""), "{first}");
    assert!(first.contains("lichess.org/analysis/4k3/8/8/8/8/8/8/4K3_w_-_-_0_1"), "{first}");
    assert!(window.state().book().unwrap().paths().any(|path| path.contains("dg_")));
    // There is nothing left to repair, and a list is told so.
    let log = do_list(&mut window, &folder.0, "BuildBook\nSave\n");
    assert!(log.contains("This book carries no PGN.") && log.ends_with("List Failed"), "{log}");
    put(&mut window, "a.xhtml", &game(kings));
    let log = do_list(&mut window, &folder.0, "BuildBook\nSave\n");
    assert!(log.contains("headers: 1, diagrams: 1") && log.ends_with("List Completed"), "{log}");
}
