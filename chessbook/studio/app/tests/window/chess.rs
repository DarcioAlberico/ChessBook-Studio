//! Games and diagrams, as the user works with them.

use std::io::{BufRead, Write};
use std::time::{Duration, Instant};

use eframe::egui::OutputCommand;
use sigil_chess::board::Board;

use super::*;

const TWO: &str = "[Event \"Copa\"]\n[White \"Ana\"]\n[Black \"Bia\"]\n[Result \"1-0\"]\n\n\
                   1. e4 e5 (1... c5 2. Nf3) 2. Nf3 Nc6 1-0\n\n\
                   [Event \"Copa\"]\n[White \"Caio\"]\n[Black \"Davi\"]\n[Result \"*\"]\n\n\
                   1. d4 d5 *\n";

/// A file that goes away with the test.
pub struct Scrap(pub PathBuf);

impl Scrap {
    pub fn new(name: &str, data: &[u8]) -> Scrap {
        let path = std::env::temp_dir().join(format!("studio-{}-{name}", std::process::id()));
        std::fs::write(&path, data).unwrap();
        Scrap(path)
    }
}

impl Drop for Scrap {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Goes on until something is there: work beside the window takes its time, and
/// a window that shows so never comes to rest.
pub fn wait(window: &mut Window, what: &str, is_there: impl Fn(&Window) -> bool) {
    let start = Instant::now();
    while !is_there(window) {
        assert!(start.elapsed() < Duration::from_secs(60), "never came: {what}");
        std::thread::sleep(Duration::from_millis(5));
        window.step();
    }
    settle(window);
}

/// Lets what moves come to rest, but for what goes on as long as some work does.
pub fn settle(window: &mut Window) {
    for _ in 0..8 {
        if window.run_ok().is_some() {
            return;
        }
    }
}

/// Until the book is built again.
fn wait_for_book(window: &mut Window) {
    wait(window, "the book", |window| !has(window, "Building the book..."));
    assert!(has(window, "Built 2 game(s) into"));
}

pub fn has(window: &Window, label: &str) -> bool {
    window.query_all_by_label_contains(label).next().is_some()
}

/// Clicks a button after which the window may not come to rest.
pub fn tap(window: &mut Window, label: &str) {
    window.get_all_by_role_and_label(Role::Button, label).last().unwrap().click();
    settle(window);
}

pub fn chess(window: &mut Window, label: &str) {
    window.get_by_role_and_label(Role::Button, "Chess").click();
    settle(window);
    window.get_by_label_contains(label).click();
    settle(window);
}

fn put_cursor(window: &mut Window, after: &str) {
    let editor = window.get_by_role(Role::MultilineTextInput);
    editor.focus();
    let text = editor.value().unwrap();
    settle(window);
    press_on(window, CTRL, Key::Home);
    let at = text.find(after).unwrap_or_else(|| panic!("no {after} in {text}")) + after.len();
    for _ in text[..at].chars() {
        window.key_press_modifiers(NONE, Key::ArrowRight);
    }
    settle(window);
}

fn press_on(window: &mut Window, modifiers: Modifiers, key: Key) {
    window.key_press_modifiers(modifiers, key);
    settle(window);
}

/// A book of both games.
fn imported() -> Window {
    let pgn = Scrap::new(&format!("{:?}.pgn", std::thread::current().id()), TWO.as_bytes());
    let mut window = window(None);
    answer(&mut window, &pgn.0);
    chess(&mut window, "Import PGN...");
    wait(&mut window, "the list of games", |window| has(window, "2 of 2 shown"));
    tap(&mut window, "Import");
    wait(&mut window, "the book", |window| window.state().book().is_some());
    window
}

fn paths(window: &Window, part: &str) -> Vec<String> {
    let book = window.state().book().unwrap();
    book.paths().filter(|path| path.contains(part)).map(str::to_string).collect()
}

fn game(window: &Window, number: usize) -> String {
    let path = paths(window, &format!("game_{number:04}.pgn")).pop().unwrap();
    text(window, &path)
}

fn open_game(window: &mut Window, number: usize) {
    let path = paths(window, &format!("game_{number:04}.pgn")).pop().unwrap();
    let name = path.rsplit('/').next().unwrap().to_string();
    if window.query_by_label(&name).is_none() {
        window.get_by_label_contains("Misc").click();
        settle(window);
    }
    window.get_all_by_label(&name).last().unwrap().click_accesskit();
    settle(window);
}

#[test]
fn the_ticked_games_of_a_file_are_made_into_a_book() {
    let pgn = Scrap::new("importar.pgn", TWO.as_bytes());
    let mut window = window(None);
    answer(&mut window, &pgn.0);
    chess(&mut window, "Import PGN...");
    wait(&mut window, "the list of games", |window| has(window, "2 of 2 shown"));
    let ticks = window.get_all_by_role(Role::CheckBox);
    let mut ticks = ticks
        .filter(|node| node.accesskit_node().label().is_some_and(|label| label.contains("Ana")));
    ticks.next().unwrap().click();
    drop(ticks);
    settle(&mut window);
    window.get_by_label("2 of 2 shown · 1 will be imported");
    tap(&mut window, "Import");
    wait(&mut window, "the book", |window| window.state().book().is_some());
    let book = window.state().book().unwrap();
    assert_eq!((book.problem(), book.package().title.as_str()), (None, "Chess Games"));
    assert!(book.is_modified());
    assert!(game(&window, 1).contains("[White \"Caio\"]"));
    assert_eq!(paths(&window, ".pgn").len(), 1);
    window.get_by_label_contains("Built 1 game(s) into");
}

#[test]
fn a_file_of_games_the_program_was_started_with_is_imported() {
    let pgn = Scrap::new("inicio.pgn", TWO.as_bytes());
    let mut window = window(None);
    window.state_mut().start(&pgn.0);
    wait(&mut window, "the list of games", |window| has(window, "2 of 2 shown"));
}

#[test]
fn a_file_without_games_is_no_book() {
    let pgn = Scrap::new("vazio.pgn", b"\n");
    let mut window = window(None);
    answer(&mut window, &pgn.0);
    chess(&mut window, "Import PGN...");
    wait(&mut window, "the refusal", |window| has(window, "No games were found in"));
    tap(&mut window, "Cancel");
    assert!(window.state().book().is_none());
}

#[test]
fn the_board_goes_with_the_cursor_through_a_game() {
    let mut window = imported();
    open_game(&mut window, 1);
    window.get_by_label("Chess board");
    let source = window.get_by_role(Role::MultilineTextInput).rect();
    assert!(source.width() > 250.0, "there is room for the source: {source:?}");
    // The tab of the game is in sight, however many there are.
    let tabs = window.get_all_by_label("game_0001.pgn");
    assert!(tabs.map(|tab| tab.rect()).any(|tab| source.x_range().contains(tab.center().x)));
    put_cursor(&mut window, "1.e4");
    window.get_by_label("e4, White pawn");
    window.get_by_label("Black to move");
    put_cursor(&mut window, "c5 2.Nf3");
    window.get_by_label_contains("(variation)");
    window.get_by_label("c5, Black pawn");
    tap(&mut window, "Go to the end of the game");
    window.get_by_label("c6, Black knight");
    tap(&mut window, "Previous move");
    window.get_by_label("c6, empty");
    tap(&mut window, "Go to the start of the game");
    window.get_by_label("e2, White pawn");
}

#[test]
fn a_variation_is_promoted_from_the_list_and_undone_in_the_text() {
    let mut window = imported();
    open_game(&mut window, 1);
    let before = game(&window, 1);
    window.get_by_role_and_label(Role::Button, "1… c5").click_secondary();
    settle(&mut window);
    tap(&mut window, "Promote to main line");
    let after = game(&window, 1);
    assert!(after.contains("1.e4 c5 (1...e5 2.Nf3 Nc6 ) 2.Nf3"), "{after}");
    window.get_by_label("c5, Black pawn");
    window.get_by_role(Role::MultilineTextInput).focus();
    settle(&mut window);
    press_on(&mut window, CTRL, Key::Z);
    assert_eq!(game(&window, 1), before);
}

#[test]
fn a_move_is_played_on_the_board_by_the_mouse_and_by_the_keys() {
    let mut window = window(None);
    chess(&mut window, "Show Chess Pane");
    window.get_by_label("e2, White pawn").click();
    settle(&mut window);
    window.get_by_label("e4, empty").click();
    settle(&mut window);
    window.get_by_label("e4, White pawn");
    // From e4 up three to the pawn, and two down.
    for (key, times) in [(Key::ArrowUp, 3), (Key::Space, 1), (Key::ArrowDown, 2), (Key::Space, 1)] {
        (0..times).for_each(|_| press_on(&mut window, NONE, key));
    }
    window.get_by_label("e5, Black pawn");
    window.get_by_label("White to move");
}

#[test]
fn a_diagram_is_inserted_after_the_paragraph_of_the_cursor() {
    let sample = Sample::with("diagrama", "<html><body><p>um</p><p>dois</p></body></html>", "");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    put_cursor(&mut window, "<p>u");
    for _ in 0..2 {
        press_on(&mut window, CTRL | SHIFT, Key::D);
        window.get_by_label_contains("× ");
        tap(&mut window, "Insert");
    }
    let text = text(&window, "a.xhtml");
    let (before, after) = text.split_once("<p>um</p>").unwrap();
    assert_eq!(before, "<html><body>");
    assert_eq!(after.matches("<figure class=\"cb-diagram\"").count(), 2);
    assert!(after.ends_with("<p>dois</p></body></html>"));
    // They are the same, and need one file.
    let drawings = paths(&window, "dg_");
    assert_eq!(drawings.len(), 1);
    assert!(text.contains(&drawings[0]));
    window.get_by_label("Diagram inserted.");
}

#[test]
fn a_selected_position_is_made_into_a_diagram() {
    let fen = "8/8/8/4k3/8/8/4P3/4K3 w - - 0 1";
    let body = format!("<html><body>{fen}</body></html>");
    let sample = Sample::with("fen", &body, "");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    put_cursor(&mut window, "<body>");
    fen.chars().for_each(|_| window.key_press_modifiers(SHIFT, Key::ArrowRight));
    settle(&mut window);
    chess(&mut window, "Convert Selection to Diagram");
    window.get_all_by_label("e5, Black king").last().unwrap();
    tap(&mut window, "Insert");
    assert!(text(&window, "a.xhtml").contains(&format!("data-fen=\"{fen}\"")));
}

#[test]
fn a_book_is_built_again_out_of_its_games_and_keeps_what_the_author_wrote() {
    let mut window = imported();
    command(&mut window, "Add Blank HTML File");
    let mine = spine(&window).into_iter().find(|path| !path.contains("chapter_")).unwrap();
    open_game(&mut window, 1);
    window.get_by_role(Role::MultilineTextInput).focus();
    settle(&mut window);
    let game = game(&window, 1).replace("1.e4", "1.e4 {Comentario novo}");
    press_on(&mut window, CTRL, Key::A);
    window.event(Event::Text(game));
    settle(&mut window);
    chess(&mut window, "Rebuild Book from PGN");
    wait_for_book(&mut window);
    let chapters: String =
        paths(&window, "chapter_").iter().map(|path| text(&window, path)).collect();
    assert!(chapters.contains("Comentario novo"), "{chapters}");
    assert!(spine(&window).contains(&mine));
    assert_eq!(window.state().book().unwrap().problem(), None);
}

#[test]
fn a_rebuild_doubles_no_game_and_keeps_what_it_could_not_read() {
    let mut window = imported();
    let damaged = game(&window, 1).replace("1.e4", "1.e4 Qz9");
    open_game(&mut window, 1);
    window.get_by_role(Role::MultilineTextInput).focus();
    settle(&mut window);
    press_on(&mut window, CTRL, Key::A);
    window.event(Event::Text(damaged.clone()));
    settle(&mut window);
    chess(&mut window, "Rebuild Book from PGN");
    wait_for_book(&mut window);
    let [kept] = paths(&window, ".pgn.orig").try_into().unwrap();
    assert!(has(&window, &format!("the original is kept as {kept}")));
    assert_eq!(text(&window, &kept), damaged);
    tap(&mut window, "Close");
    // Now every game is read whole, and nothing else is set aside.
    chess(&mut window, "Rebuild Book from PGN");
    wait_for_book(&mut window);
    assert_eq!(paths(&window, "chess/games/").len(), 3);
    assert_eq!(window.state().book().unwrap().problem(), None);
}

#[test]
fn the_style_of_the_book_is_kept_with_it() {
    let mut window = imported();
    chess(&mut window, "Book Style...");
    let field = window.get_by_role_and_label(Role::TextInput, "Author:");
    field.focus();
    settle(&mut window);
    window.event(Event::Text("Autora".into()));
    settle(&mut window);
    let field = window.get_by_role_and_label(Role::TextInput, "Author:");
    assert_eq!(field.value().as_deref(), Some("Autora"));
    tap(&mut window, "Apply and rebuild");
    wait_for_book(&mut window);
    let project = paths(&window, "project.json").pop().unwrap();
    let project = text(&window, &project);
    assert!(project.contains("\"author\": \"Autora\""), "{project}");
    chess(&mut window, "Book Style...");
    let field = window.get_by_role_and_label(Role::TextInput, "Author:");
    assert_eq!(field.value().as_deref(), Some("Autora"));
}

#[test]
fn a_book_gives_away_its_games_and_itself_as_a_page() {
    let mut window = imported();
    let page = Scrap::new("pagina.html", b"");
    let games = Scrap::new("saida.pgn", b"");
    answer(&mut window, &games.0);
    chess(&mut window, "Export PGN...");
    let games = std::fs::read_to_string(&games.0).unwrap();
    assert_eq!(games.matches("[White ").count(), 2);
    answer(&mut window, &page.0);
    window.get_by_role_and_label(Role::Button, "Chess").click();
    settle(&mut window);
    window.get_by_label_contains("Save Book As").click();
    settle(&mut window);
    window.get_by_label_contains("Single HTML File...").click();
    settle(&mut window);
    let page = std::fs::read_to_string(&page.0).unwrap();
    assert!(page.contains("Caio") && page.contains("data:image/svg+xml") | !page.contains("<img"));
}

#[test]
fn a_design_is_seen_before_the_book_is_built_with_it() {
    let mut window = imported();
    let before = paths(&window, "");
    chess(&mut window, "Book Style...");
    window.get_by_role_and_label(Role::Button, "Sample page").click();
    let start = Instant::now();
    let address = loop {
        assert!(start.elapsed() < Duration::from_secs(60), "the sample never came");
        window.step();
        let opened = window.output().platform_output.commands.iter().find_map(|it| match it {
            OutputCommand::OpenUrl(open) => Some(open.url.clone()),
            _ => None,
        });
        if let Some(address) = opened {
            break address;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    settle(&mut window);
    assert!(address.starts_with("file:///") && address.ends_with("/sample.html"), "{address}");
    // Nothing of the book changed.
    tap(&mut window, "Cancel");
    assert_eq!(paths(&window, ""), before);
}

#[test]
fn what_the_plugins_have_is_told_or_why_it_cannot_be() {
    let mut window = window(None);
    window.state_mut().set_sigil(env!("CARGO_MANIFEST_DIR"), "");
    chess(&mut window, "Diagnostics...");
    assert!(has(&window, "The chess plugins cannot work"));
    tap(&mut window, "Close");
    let sigil = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Resource_Files");
    window.state_mut().set_sigil(&sigil.to_string_lossy(), "");
    chess(&mut window, "Diagnostics...");
    // What it says depends on what the Python here has.
    wait(&mut window, "what Python has", |window| {
        has(window, "Core version") || has(window, "The chess plugins cannot work")
    });
}

#[test]
fn the_chess_fonts_are_known_without_a_plugin() {
    let mut window = imported();
    chess(&mut window, "Manage Chess Fonts...");
    wait(&mut window, "the fonts", |window| has(window, "Chess Merida"));
    // Whether the font itself is on this machine is another matter.
    for name in ["Chess Alpha", "Chess Leipzig", "Chess Motif"] {
        assert!(has(&window, name), "{name}");
    }
    assert!(!has(&window, "will not load"));
    window.get_by_label_contains("Chess Merida").click();
    settle(&mut window);
    assert!(has(&window, "Family: Chess Merida"));
    tap(&mut window, "Close");
    // A book may have its diagrams in any of them.
    chess(&mut window, "Book Style...");
    window.get_by_label_contains("Draw figurines with the chess font").click();
    settle(&mut window);
    window.get_by_role_and_label(Role::ComboBox, "Chess font:").click();
    settle(&mut window);
    window.get_by_label("chess-leipzig").click();
    settle(&mut window);
    tap(&mut window, "Apply and rebuild");
    wait_for_book(&mut window);
    let project = text(&window, &paths(&window, "project.json").pop().unwrap());
    assert!(project.contains("\"font_profile\": \"chess-leipzig\""), "{project}");
}

#[test]
fn a_book_that_was_prepared_for_translation_gets_its_diagrams_in_a_font() {
    let mut window = imported();
    chess(&mut window, "Book Style...");
    window.get_by_label_contains("Prepare for online translation").click();
    settle(&mut window);
    tap(&mut window, "Apply and rebuild");
    wait_for_book(&mut window);
    let style = |window: &Window| text(window, &paths(window, "chessbook.css").pop().unwrap());
    assert!(!style(&window).contains("Chess Merida"));
    chess(&mut window, "Rebuild Book from PGN");
    wait_for_book(&mut window);
    assert!(style(&window).contains("Chess Merida"));
    let project = text(&window, &paths(&window, "project.json").pop().unwrap());
    assert!(project.contains("\"diagram_mode\": \"font\""), "{project}");
    assert!(game(&window, 1).contains("[White \"Ana\"]"));
}

/// A diagram seen from Black's side, as a book may have one.
const PICTURE: &[u8] = include_bytes!("../../../../tests/corpus/diagrams/midgame_black.png");
const MIDDLE: &str = "r1bq1rk1/pp2ppbp/3p1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R";

fn book_with_pictures(name: &str) -> Sample {
    let sample = Sample::with(
        name,
        "<html><body><p><img src=\"um.png\"/></p></body></html>",
        "<html><body><p>x <img src=\"branco.png\" alt=\"\"/> y</p></body></html>",
    );
    let mut book = Book::open(&sample.0).unwrap();
    let white = resvg::tiny_skia::Pixmap::new(64, 64).unwrap().encode_png().unwrap();
    let files = vec![("um.png".to_string(), PICTURE.to_vec()), ("branco.png".to_string(), white)];
    book.add_built(files).unwrap();
    book.save(&sample.0).unwrap();
    sample
}

#[test]
fn a_picture_of_the_book_gives_way_to_the_diagram_it_shows() {
    let sample = book_with_pictures("ler");
    let mut window = window(Some(&sample.0));
    window.get_by_label_contains("Images").click();
    settle(&mut window);
    window.get_by_label("um.png").click();
    settle(&mut window);
    chess(&mut window, "Read Diagram from Image...");
    wait(&mut window, "the reading", |window| has(window, "per cent confident"));
    window.get_all_by_label("f1, White bishop").last().unwrap();
    tap(&mut window, "Insert Diagram");
    let text = text(&window, "a.xhtml");
    assert!(text.contains(&format!("data-fen=\"{MIDDLE} ")), "{text}");
    assert!(!text.contains("um.png"));
    assert!(window.state().book().unwrap().contains("um.png"), "the picture stays");
}

const REPLACE: &str = "Replace the Approved";

fn is_disabled(window: &Window, label: &str) -> bool {
    window.get_by_label(label).accesskit_node().is_disabled()
}

/// The pictures that can be ticked in the list.
fn ticks(window: &Window) -> Vec<String> {
    let boxes = window.query_all_by_role(Role::CheckBox);
    let names = boxes.filter_map(|node| node.accesskit_node().label());
    names.filter(|label| label.contains(".png")).collect()
}

/// Reads every picture of the book, and waits for the last.
fn read_all(window: &mut Window, said: &str) {
    tap(window, "Read Diagrams");
    wait(window, "the readings", |window| has(window, said));
    wait(window, "the end", |window| window.query_by_label("Stop").is_none());
}

#[test]
fn every_picture_is_read_and_only_what_the_user_approves_gives_way() {
    let sample = book_with_pictures("todos");
    let mut window = window(Some(&sample.0));
    chess(&mut window, "Read All Diagrams in Book...");
    read_all(&mut window, "1 of 2 images read");
    assert!(has(&window, " 0 approved for replacement"));
    assert!(ticks(&window).is_empty(), "nobody has looked at them: {:?}", ticks(&window));
    assert!(is_disabled(&window, REPLACE));
    tap(&mut window, "Review...");
    wait(&mut window, "the picture", |window| has(window, "per cent confident"));
    tap(&mut window, "The position is right");
    assert!(has(&window, " 1 approved for replacement"), "it was the last to look at");
    assert_eq!(ticks(&window).len(), 1);
    tap(&mut window, REPLACE);
    wait(&mut window, "the end", |window| has(window, "1 diagram(s) replaced across 1 file(s)."));
    assert!(text(&window, "a.xhtml").contains("cb-diagram"));
    assert!(text(&window, "b.xhtml").contains("branco.png"));
}

/// The chapter with the three diagrams of a book that was scanned.
fn scanned(name: &str) -> Sample {
    let sample = Sample::with(
        name,
        "<html><body>\n<p><img src=\"um.png\"/></p>\n<p><img src=\"dois.png\"/></p>\n\
         <p><img src=\"tres.png\"/></p>\n</body></html>",
        "<html><body/></html>",
    );
    let png = |placement: &str, turned: f64| {
        let pixels = sample::page(placement, 600, turned);
        let mut png = std::io::Cursor::new(Vec::new());
        let picture = image::GrayImage::from_raw(600, 600, pixels).unwrap();
        picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
        png.into_inner()
    };
    let mut book = Book::open(&sample.0).unwrap();
    let files = [
        ("um.png", png(SCANNED[0], 0.0)),
        ("dois.png", png(SCANNED[1], 4.0)),
        ("tres.png", png(SCANNED[2], -4.0)),
    ];
    book.add_built(files.map(|(name, data)| (name.to_string(), data)).into()).unwrap();
    book.save(&sample.0).unwrap();
    sample
}

const SCANNED: [&str; 3] = [
    "r2q1rk1/pp2bppp/2n1bn2/3p4/3N4/2N1B3/PPP1BPPP/R2Q1RK1",
    "8/2k5/3p4/p2P1p2/P2P1P2/8/4K3/8",
    "6k1/5ppp/8/8/8/8/r4PPP/1R4K1",
];

#[test]
fn a_scanned_book_is_read_by_the_network_and_put_back_by_undo() {
    let sample = scanned("digitalizado");
    let mut window = window(Some(&sample.0));
    chess(&mut window, "Read All Diagrams in Book...");
    read_all(&mut window, "3 of 3 images read");
    assert!(ticks(&window).is_empty() && is_disabled(&window, REPLACE));
    tap(&mut window, "Review...");
    // One is left as it is, one approved by the key and one by the button.
    wait(&mut window, "the first", |window| has(window, "Read by the trained network"));
    tap(&mut window, "Leave This One");
    wait(&mut window, "the second", |window| has(window, "Read by the trained network"));
    press_on(&mut window, Modifiers::NONE, Key::Enter);
    wait(&mut window, "the third", |window| has(window, "Read by the trained network"));
    tap(&mut window, "The position is right");
    assert!(has(&window, " 2 approved for replacement"));
    let before = text(&window, "a.xhtml");
    tap(&mut window, REPLACE);
    wait(&mut window, "the end", |window| has(window, "2 diagram(s) replaced across 1 file(s)."));
    tap(&mut window, "Close");
    let figures = |window: &Window| text(window, "a.xhtml").matches("<figure").count();
    assert_eq!(figures(&window), 2);
    let after = text(&window, "a.xhtml");
    let right = SCANNED.iter().filter(|placement| after.contains(&format!("\"{placement} ")));
    assert_eq!(right.count(), 2, "{after}");

    click(&mut window, "a.xhtml");
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(figures(&window), 1, "each is undone by itself");
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(text(&window, "a.xhtml"), before);
}

#[test]
fn a_position_set_up_by_hand_takes_the_place_of_what_could_not_be_read() {
    let sample = book_with_pictures("a-mao");
    let mut window = window(Some(&sample.0));
    window.get_by_label_contains("Images").click();
    settle(&mut window);
    window.get_by_label("branco.png").click();
    settle(&mut window);
    chess(&mut window, "Read Diagram from Image...");
    wait(&mut window, "the reading", |window| has(window, "No board was found in this image"));
    assert!(is_disabled(&window, "Insert Diagram"));
    window.get_all_by_label("Position as FEN").last().unwrap().focus();
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::A);
    window.event(Event::Text(format!("{} w - - 0 1", SCANNED[1])));
    window.run();
    press(&mut window, Modifiers::NONE, Key::Enter);
    tap(&mut window, "Insert Diagram");
    let text = text(&window, "b.xhtml");
    assert!(text.contains(SCANNED[1]) && !text.contains("branco.png"), "{text}");
}

/// A scanned page with two diagrams side by side and something below them.
fn page_of_two() -> Vec<u8> {
    let (width, height) = (1000, 700);
    let mut page = image::GrayImage::from_pixel(width, height, image::Luma([245]));
    for (left, placement) in [(0, SCANNED[0]), (500, SCANNED[1])] {
        let board = image::GrayImage::from_raw(500, 500, sample::page(placement, 500, 0.0));
        image::imageops::replace(&mut page, &board.unwrap(), left, 0);
    }
    for x in 100..900 {
        page.put_pixel(x, 620, image::Luma([10]));
    }
    let mut png = std::io::Cursor::new(Vec::new());
    page.write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

#[test]
fn the_boards_of_a_page_are_drawn_anew_and_the_rest_of_it_stays() {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" \
               xmlns:xlink=\"http://www.w3.org/1999/xlink\"><image xlink:href=\"pagina.png\"/></svg>";
    let body = format!("<html><body><p><img src=\"pagina.png\" alt=\"x\"/></p>{svg}</body></html>");
    let sample = Sample::with("pagina", &body, "<html><body/></html>");
    let mut book = Book::open(&sample.0).unwrap();
    book.add_built(vec![("pagina.png".to_string(), page_of_two())]).unwrap();
    book.save(&sample.0).unwrap();

    let mut window = window(Some(&sample.0));
    window.get_by_label_contains("Images").click();
    settle(&mut window);
    window.get_by_label("pagina.png").click();
    settle(&mut window);
    chess(&mut window, "Read Diagram from Image...");
    wait(&mut window, "the reading", |window| has(window, "Read by the trained network"));
    assert!(has(&window, "only one of them was read"));
    assert!(has(&window, "Draw only the board anew and keep the rest of the image"));
    tap(&mut window, "Read Every Board of This Image");
    wait(&mut window, "the readings", |window| has(window, "1 of 1 images read"));
    wait(&mut window, "the end", |window| window.query_by_label("Stop").is_none());
    assert!(has(&window, "pagina.png (1/2)") && has(&window, "pagina.png (2/2)"));
    assert!(has(&window, "the rest of the image stays"));
    tap(&mut window, "Review...");
    for _ in 0..2 {
        wait(&mut window, "a board", |window| has(window, "Read by the trained network"));
        assert!(has(&window, "Show the whole image"), "the board is shown from near");
        tap(&mut window, "The position is right");
    }
    assert!(has(&window, " 2 approved for replacement, freeing about 0 KB"));
    let before = text(&window, "a.xhtml");
    tap(&mut window, REPLACE);
    wait(&mut window, "the end", |window| has(window, "2 diagram(s) replaced across 1 file(s)."));
    tap(&mut window, "Close");

    let after = text(&window, "a.xhtml");
    assert_eq!(after, before.replace("pagina.png", "pagina_restored.png"));
    let new = window.state().book().unwrap().bytes("pagina_restored.png").unwrap();
    let picture = image::load_from_memory(&new).unwrap().into_luma8();
    let scale = picture.width() / 1000;
    assert_eq!(picture.dimensions(), (1000 * scale, 700 * scale));
    assert!(picture.get_pixel(500 * scale, 620 * scale + scale / 2).0[0] < 60, "the line stays");
    let grey = sigil_chess::vision::decode::decode(&new, "a.png").unwrap();
    let read = sigil_chess::vision::trained::read_each(grey.view(), Default::default());
    let placements: Vec<&str> = read.iter().map(|read| read.placement.as_str()).collect();
    assert_eq!(placements, SCANNED[..2]);

    click(&mut window, "a.xhtml");
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::Z);
    assert_eq!(text(&window, "a.xhtml"), before);
}

#[test]
fn a_position_is_turned_around_with_what_was_corrected_in_it() {
    let sample = scanned("girar");
    let mut window = window(Some(&sample.0));
    window.get_by_label_contains("Images").click();
    settle(&mut window);
    window.get_by_label("um.png").click();
    settle(&mut window);
    chess(&mut window, "Read Diagram from Image...");
    wait(&mut window, "the reading", |window| has(window, "Read by the trained network"));
    assert!(has(&window, "Guessed, check these: which way round it is"));
    let fen = |window: &Window| {
        let mut fields = window.get_all_by_role(Role::TextInput);
        fields.find_map(|node| node.value().filter(|text| text.contains('/'))).unwrap()
    };
    assert!(fen(&window).starts_with(SCANNED[0]), "{}", fen(&window));
    // A pawn that was not seen, and then the other side of the board.
    let corrected = SCANNED[0].replace("3p4/3N4", "3p4/3N3P");
    let all: Vec<_> = window.get_all_by_role(Role::TextInput).collect();
    let field = all.into_iter().find(|node| node.value().is_some_and(|text| text.contains('/')));
    field.unwrap().focus();
    window.run();
    press(&mut window, Modifiers::COMMAND, Key::A);
    window.event(Event::Text(format!("{corrected} b - - 0 1")));
    window.run();
    press(&mut window, Modifiers::NONE, Key::Enter);
    let mut lists = window.get_all_by_role(Role::ComboBox);
    let sides = lists.find(|node| node.value().as_deref() == Some("Detect automatically"));
    sides.unwrap().click();
    drop(lists);
    window.run();
    window.get_by_label("Black at the bottom").click();
    settle(&mut window);
    let turned: String = corrected.chars().rev().collect();
    assert!(fen(&window).starts_with(&format!("{turned} b ")), "{}", fen(&window));
    assert!(has(&window, "Read: which way round it is (you said)"));
    // On its head it is another position.
    window.get_by_role_and_label(Role::CheckBox, "The picture is upside down").click();
    window.step();
    wait(&mut window, "the other reading", |window| !fen(window).starts_with(&turned));
    assert!(has(&window, "Read by the trained network"));
}

#[test]
fn the_chess_of_a_book_is_checked_and_the_problem_gone_to() {
    let body = "<html><body>\n<figure class=\"cb-diagram\" data-fen=\"8/8/8 w - - 0 1\" \
                data-mode=\"svg\"><img src=\"nada.svg\" alt=\"\"/></figure>\n</body></html>";
    let sample = Sample::with("validar", body, "<html><body/></html>");
    let mut window = window(Some(&sample.0));
    chess(&mut window, "Validate Chess");
    wait(&mut window, "the issues", |window| has(window, "error(s)"));
    let row = window.get_all_by_label_contains("a.xhtml, 2").next().expect("where it is");
    row.click();
    settle(&mut window);
    tap(&mut window, "Go");
    assert_at(&window, 2, 1);
}

/// Run by the test below as another program: an engine that knows one line for
/// White and one for Black, and that White is better.
#[test]
#[ignore = "it is the engine of another test"]
fn an_engine() {
    let mut board = Board::starting();
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let said = match words.as_slice() {
            ["uci", ..] => "id name Motor de teste\nid author testes\n\
                 option name MultiPV type spin default 1 min 1 max 8\nuciok\n"
                .to_string(),
            ["isready", ..] => "readyok\n".into(),
            ["position", "startpos", rest @ ..] => {
                board = Board::starting();
                play(&mut board, rest);
                continue;
            }
            ["position", "fen", rest @ ..] => {
                board = Board::from_fen(&rest[..6].join(" ")).unwrap();
                play(&mut board, &rest[6..]);
                continue;
            }
            ["go", ..] => {
                let best = board.legal_moves().into_iter().map(|it| it.uci()).min().unwrap();
                // Black has just thrown a queen's worth away.
                let score = if board.turn.is_white() { 900 } else { -30 };
                format!("info depth 9 multipv 1 score cp {score} pv {best}\nbestmove {best}\n")
            }
            ["quit"] => return,
            _ => continue,
        };
        write!(out, "{said}").unwrap();
        out.flush().unwrap();
    }
}

fn play(board: &mut Board, words: &[&str]) {
    for word in words.iter().filter(|word| **word != "moves") {
        board.push_uci(word).unwrap();
    }
}

/// Has the engine be the function above. This is the one test that starts it,
/// for the program has one engine at a time.
#[test]
fn an_engine_is_chosen_follows_the_board_and_judges_a_game() {
    let mut window = imported();
    open_game(&mut window, 2);
    window.state_mut().set_engine(
        &std::env::current_exe().unwrap().display().to_string(),
        &["chess::an_engine", "--exact", "--ignored", "--nocapture"],
    );
    chess(&mut window, "Analyse Position");
    wait(&mut window, "the evaluation", |window| has(window, "depth 9"));
    window.get_by_label("+9.00");
    chess(&mut window, "Analyse Position");
    assert!(!has(&window, "depth 9"));

    let before = game(&window, 2);
    chess(&mut window, "Analyse Game...");
    wait(&mut window, "the plan", |window| has(window, "position(s) to look at"));
    tap(&mut window, "Analyse");
    wait(&mut window, "the judgement", |window| has(window, "Black: 1 blunders"));
    assert_eq!(game(&window, 2), before, "nothing is written unless it is ticked");
    let row = window.get_all_by_role(Role::CheckBox).find(|node| {
        node.accesskit_node().label().is_some_and(|label| label.starts_with("1... d5"))
    });
    row.expect("a move to tick").click();
    settle(&mut window);
    tap(&mut window, "Apply Ticked");
    let after = game(&window, 2);
    assert!(after.contains("d5 $4"), "{after}");
    window.get_by_label("1 annotation(s) applied, 0 diagram(s) inserted.");
}

#[test]
fn a_pdf_is_asked_for_and_begins_to_be_written() {
    let sample = Sample::new("pdf");
    let mut window = window(Some(&sample.0));
    window.get_by_role_and_label(Role::Button, "Chess").click();
    settle(&mut window);
    window.get_by_label_contains("Save Book As").click();
    settle(&mut window);
    window.get_by_label("PDF...").click();
    settle(&mut window);
    if !cfg!(windows) {
        assert!(has(&window, "choose to save as PDF in the dialog to print."));
        return;
    }
    for name in ["Number the pages", "Begin each chapter on a new page", "Open the PDF when"] {
        assert!(has(&window, name), "{name}");
    }
    let place = std::env::temp_dir().join(format!("studio-{}-pdf.pdf", std::process::id()));
    answer(&mut window, &place);
    tap(&mut window, "Save...");
    assert!(has(&window, "Writing the PDF..."));
}
