//! The changes to the whole book, taken back and done again.

use super::*;

fn files(window: &Window) -> Vec<(String, Vec<u8>)> {
    let book = window.state().book().unwrap();
    book.paths().map(|path| (path.to_string(), book.bytes(path).unwrap().to_vec())).collect()
}

fn undo(window: &mut Window) {
    press(window, CTRL_ALT, Key::Z);
}

fn redo(window: &mut Window) {
    press(window, CTRL_ALT, Key::Y);
}

fn delete(window: &mut Window, name: &str) {
    pick(window, name, NONE);
    press(window, NONE, Key::Delete);
    window.get_by_label_contains("Undo Book Change takes it back");
    button(window, "Delete");
}

#[test]
fn a_deleted_file_comes_back_with_what_there_was_to_undo_in_it() {
    let sample = Sample::new("desfazer-exclusao");
    let mut window = window(Some(&sample.0));
    pick(&mut window, "b.xhtml", NONE);
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    write(&mut window, "novo");
    let before = files(&window);
    let order = spine(&window);
    delete(&mut window, "b.xhtml");
    let after = files(&window);
    assert!(window.query_by_label("b.xhtml").is_none() && after != before);
    undo(&mut window);
    window.get_by_label_contains("The last change of the book was undone. Files: 2");
    assert!(files(&window) == before && spine(&window) == order && is_modified(&window));
    redo(&mut window);
    assert!(files(&window) == after);
    undo(&mut window);
    pick(&mut window, "b.xhtml", NONE);
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, CTRL, Key::Z);
    assert!(!text(&window, "b.xhtml").contains("novo"));
    // There is nothing else to take back.
    undo(&mut window);
    window.get_by_label_contains("There is no change of the book to undo.");
}

#[test]
fn a_renamed_chapter_goes_back_with_its_tab_and_the_links_to_it() {
    let sample = Sample::with("desfazer-nome", "<a href='b.xhtml'>b</a>", "<p>b</p>");
    let mut window = window(Some(&sample.0));
    let before = files(&window);
    pick(&mut window, "b.xhtml", NONE);
    command(&mut window, "Rename");
    name(&mut window, "Name", "fim");
    assert_eq!(text(&window, "a.xhtml"), "<a href='fim.xhtml'>b</a>");
    undo(&mut window);
    assert!(files(&window) == before);
    // The tab shows it still.
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    write(&mut window, "x");
    assert!(text(&window, "b.xhtml").contains('x'));
}

#[test]
fn what_was_written_since_is_asked_about_and_comes_back_too() {
    let sample = Sample::with("desfazer-depois", "<a href='b.xhtml'>b</a>", "<p>b</p>");
    let mut window = window(Some(&sample.0));
    pick(&mut window, "b.xhtml", NONE);
    command(&mut window, "Rename");
    name(&mut window, "Name", "fim");
    pick(&mut window, "a.xhtml", NONE);
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    write(&mut window, "novo");
    let written = files(&window);
    undo(&mut window);
    window.get_by_label_contains("will lose what was changed in them");
    button(&mut window, "Cancel");
    assert!(files(&window) == written);
    undo(&mut window);
    button(&mut window, "Continue");
    assert_eq!(text(&window, "a.xhtml"), "<a href='b.xhtml'>b</a>");
    redo(&mut window);
    assert!(files(&window) == written);
}

#[test]
fn saving_does_not_stand_in_the_way() {
    let sample = Sample::new("desfazer-salvo");
    let mut window = window(Some(&sample.0));
    delete(&mut window, "b.xhtml");
    press(&mut window, CTRL, Key::S);
    assert!(!is_modified(&window));
    undo(&mut window);
    assert!(window.query_by_label("b.xhtml").is_some() && is_modified(&window));
    press(&mut window, CTRL, Key::S);
    assert!(Book::open(&sample.0).unwrap().package().spine.contains(&"b.xhtml".to_string()));
}

#[test]
fn what_is_replaced_in_many_files_is_undone_at_once() {
    let sample = Sample::with("desfazer-troca", "<p>torre</p>", "<p>torre</p>");
    let mut window = window(Some(&sample.0));
    pick(&mut window, "a.xhtml", NONE);
    let before = files(&window);
    look_for(&mut window, "torre", "dama");
    choose(&mut window, "Current File", "All HTML Files");
    press(&mut window, CTRL_ALT, Key::A);
    assert_eq!(text(&window, "b.xhtml"), "<p>dama</p>");
    undo(&mut window);
    assert!(files(&window) == before);
    redo(&mut window);
    assert_eq!(text(&window, "a.xhtml"), "<p>dama</p>");
    // Each file can still be undone alone, and the rest then goes back.
    pick(&mut window, "a.xhtml", NONE);
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(&mut window, CTRL, Key::Z);
    assert_eq!(text(&window, "a.xhtml"), "<p>torre</p>");
    undo(&mut window);
    assert!(files(&window) == before);
}
