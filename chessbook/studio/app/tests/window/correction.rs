//! The check, the repair and the spelling, as the user works with them.

use super::*;

fn has(window: &Window, label: &str) -> bool {
    window.query_all_by_label_contains(label).next().is_some()
}

/// A folder with the user's dictionaries and words, which goes away with the
/// test.
struct Lexicons(PathBuf);

impl Lexicons {
    fn new(name: &str) -> Lexicons {
        let path = std::env::temp_dir().join(format!("studio-{}-{name}", std::process::id()));
        let folder = path.join("hunspell_dictionaries");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("pt_BR.aff"), "SET UTF-8\nTRY aeo\n").unwrap();
        std::fs::write(folder.join("pt_BR.dic"), "3\ncavalo\ntorre\no\n").unwrap();
        Lexicons(path)
    }
}

impl Drop for Lexicons {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A book in Portuguese whose user has a dictionary of three words.
fn spelled(sample: &Sample, lexicons: &Lexicons) -> Window {
    let mut window = window(Some(&sample.0));
    window.state_mut().set_user_folder(&lexicons.0);
    window
}

#[test]
fn the_check_lists_the_mistakes_and_goes_to_one() {
    let sample = Sample::with("checar", "<p>\n<b>x</p>\n<p a=b>y</p>", "<p>b</p>");
    let mut window = window(Some(&sample.0));
    assert!(has(&window, "Chapters with mistakes in their code: 1"));
    press(&mut window, NONE, Key::F7);
    let nested = "Improperly nested tags: parsing end tag \"p\" but current parse path is \"p.b\"";
    let row = format!("a.xhtml, 2, 5, {nested}");
    let list = std::env::temp_dir().join(format!("studio-{}-lista.txt", std::process::id()));
    answer(&mut window, &list);
    button(&mut window, "Export All...");
    let written = std::fs::read_to_string(&list).unwrap();
    std::fs::remove_file(&list).unwrap();
    assert!(written.contains(&format!("a.xhtml\t2\t5\t{nested}\n")), "{written}");
    // The next one of the same chapter is there as well.
    assert!(written.contains("a.xhtml\t3\t1\tAttribute \"a\" has missing quotes"), "{written}");
    assert!(has(&window, &format!("Problems found: {}", written.lines().count())));
    button(&mut window, &row);
    button(&mut window, "Go");
    assert_at(&window, 2, 5);
}

#[test]
fn a_book_that_is_repaired_has_no_mistakes_and_each_chapter_can_be_undone() {
    let sample = Sample::with("reparar", "<p>a<b>b", "<p>x</p>");
    let mut window = window(Some(&sample.0));
    tool(&mut window, "Mend All HTML Files");
    assert!(has(&window, "Chapters changed: 2"));
    assert!(text(&window, "a.xhtml").contains("<body>\n<p>a<b>b</b></p>\n</body>"));
    press(&mut window, NONE, Key::F7);
    assert!(has(&window, "No problems found!"));
    button(&mut window, "Close");
    tool(&mut window, "Mend All HTML Files");
    assert!(has(&window, "There was nothing to change in the chapters."));
    tool(&mut window, "Mend and Prettify All HTML Files");
    assert!(text(&window, "a.xhtml").contains("\n  <p>a<b>b</b></p>\n"));
    click(&mut window, "a.xhtml");
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, CTRL, Key::Z);
    press(&mut window, CTRL, Key::Z);
    assert_eq!(text(&window, "a.xhtml"), "<p>a<b>b");
    assert!(text(&window, "b.xhtml").contains("\n  <p>x</p>\n"));
}

#[test]
fn the_wrong_words_are_visited_and_taught() {
    let lexicons = Lexicons::new("visitar");
    let sample =
        Sample::with("visitar", "<p lang='pt'>bispo</p>", "<p lang='pt'>O cavallo e a torre</p>");
    let mut window = spelled(&sample, &lexicons);
    press(&mut window, NONE, Key::F4);
    // The book is read from `b.xhtml` on. "O" is in the dictionary.
    assert_at(&window, 1, 23);
    tool(&mut window, "Ignore Misspelled Word");
    press(&mut window, NONE, Key::F4);
    assert_at(&window, 1, 25);
    tool(&mut window, "Add Misspelled Word");
    press(&mut window, NONE, Key::F4);
    tool(&mut window, "Add Misspelled Word");
    press(&mut window, NONE, Key::F4);
    assert_at(&window, 1, 19);
    let words = std::fs::read_to_string(lexicons.0.join("user_dictionaries/default")).unwrap();
    assert_eq!(words, "e\na\n");
    tool(&mut window, "Ignore Misspelled Word");
    press(&mut window, NONE, Key::F4);
    assert!(has(&window, "No misspelled words found."));
    tool(&mut window, "Clear Ignored Words");
    press(&mut window, NONE, Key::F4);
    // The first one ignored, for the search goes on from "bispo".
    assert_at(&window, 1, 23);
}

#[test]
fn a_wrong_word_is_put_right_all_over_the_book() {
    let lexicons = Lexicons::new("trocar");
    let sample = Sample::with(
        "trocar",
        "<p lang='pt'>cavallo <i title='cavallo'>cavallo</i></p>",
        "<p lang='pt'>cavallo <i lang='ja'>cavallo</i></p>",
    );
    let mut window = spelled(&sample, &lexicons);
    press(&mut window, CTRL_ALT, Key::Q);
    assert!(has(&window, "No dictionary for: ja"));
    assert!(has(&window, "Misspelled words: 1 of 2"));
    button(&mut window, "cavallo, 3, pt, Yes");
    // What is likeliest is offered already.
    button(&mut window, "Change All");
    assert!(has(&window, "Word updated.") && has(&window, "Misspelled words: 0 of 2"));
    button(&mut window, "Cancel");
    assert_eq!(text(&window, "a.xhtml"), "<p lang='pt'>cavalo <i title='cavallo'>cavalo</i></p>");
    assert_eq!(text(&window, "b.xhtml"), "<p lang='pt'>cavalo <i lang='ja'>cavallo</i></p>");
}

#[test]
fn a_marked_word_has_what_may_be_meant_in_its_menu() {
    let lexicons = Lexicons::new("menu");
    let sample = Sample::with("menu", "<p lang='pt'>cavallo</p>", "<p>b</p>");
    let mut window = spelled(&sample, &lexicons);
    click(&mut window, "Tools");
    click(&mut window, "Highlight Misspelled Words");
    press(&mut window, NONE, Key::Escape);
    click(&mut window, "a.xhtml");
    let rect = window.get_by_role(Role::MultilineTextInput).rect();
    let menu = |window: &mut Window| {
        // In the middle of the word, which is after the number of the line.
        for column in 14..60 {
            let place = Pos2::new(rect.left() + 8.0 * column as f32, rect.top() + 8.0);
            window.event(Event::PointerMoved(place));
            for pressed in [true, false] {
                let button = PointerButton::Secondary;
                window.event(Event::PointerButton { pos: place, button, pressed, modifiers: NONE });
            }
            window.run();
            if has(window, "Add To Default Dictionary") {
                return;
            }
            press(window, NONE, Key::Escape);
        }
        panic!("no menu for the word");
    };
    menu(&mut window);
    button(&mut window, "cavalo");
    assert_eq!(text(&window, "a.xhtml"), "<p lang='pt'>cavalo</p>");
}
