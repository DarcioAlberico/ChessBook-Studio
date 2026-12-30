//! The reports, the checkpoints and what changed since one.

use super::chess::{has, settle, wait};
use super::*;

const NAMED: &str = "<package version='3.0' xmlns:dc='d'><metadata>\
    <dc:identifier>urn:uuid:0a1b2c3d-0000-4000-8000-00000000000f</dc:identifier>\
    <dc:title>Finais</dc:title></metadata><manifest>\
    <item id='a' href='a.xhtml' media-type='application/xhtml+xml'/>\
    <item id='b' href='b.xhtml' media-type='application/xhtml+xml'/>\
    <item id='s' href='estilo.css' media-type='text/css'/>\
    <item id='f' href='f.png' media-type='image/png'/></manifest>\
    <spine><itemref idref='a'/><itemref idref='b'/></spine></package>";

const A: &str = "<html><head><link rel='stylesheet' href='estilo.css'/></head><body>\n\
    <p class='lance'>o rei branco</p>\n<p>fim</p>\n</body></html>";

fn named(name: &str) -> Sample {
    let sample = Sample::new(name);
    let mut image = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(30, 20).write_to(&mut image, image::ImageFormat::Png).unwrap();
    let files: [(&str, &[u8]); 6] = [
        ("mimetype", b"application/epub+zip"),
        ("livro.opf", NAMED.as_bytes()),
        ("a.xhtml", A.as_bytes()),
        ("b.xhtml", b"<html><body><p>b</p></body></html>"),
        ("estilo.css", b".lance{color:red}\n.sem{color:blue}\n"),
        ("f.png", image.get_ref()),
    ];
    write_epub(&sample.0, &files.map(|(path, data)| (path.to_string(), data))).unwrap();
    sample
}

fn open(name: &str) -> (Sample, Folder, Window) {
    let (sample, folder) = (named(name), Folder::new(name));
    let mut window = window(Some(&sample.0));
    window.state_mut().set_user_folder(&folder.0);
    click(&mut window, "a.xhtml");
    (sample, folder, window)
}

fn is_of(node: &egui_kittest::Node, label: &str) -> bool {
    node.accesskit_node().label().is_some_and(|name| name.contains(label))
}

fn row(window: &mut Window, label: &str) {
    // Its tick has the same name.
    window.get_all_by_role(Role::Button).rfind(|node| is_of(node, label)).unwrap().click();
    window.run();
}

/// Turns to another report, which may take a while to come.
fn report(window: &mut Window, present: &str, choice: &str) {
    let mut lists = window.get_all_by_role(Role::ComboBox);
    lists.find(|node| node.value().as_deref() == Some(present)).unwrap().click();
    drop(lists);
    window.run();
    window.get_by_label(choice).click();
    settle(window);
}

const CREATE: &str = "Create Checkpoint for Epub";
const RESTORE: &str = "Restore Epub from previous Checkpoint";
const COMPARE: &str = "Compare Epub against Previous Checkpoint";
const DESCRIBE: &str = "Edit Checkpoint Descriptions";
const MANAGE: &str = "Manage Checkpoint Repositories";

#[test]
fn the_book_goes_back_to_a_checkpoint_if_the_user_says_so() {
    let (sample, _folder, mut window) = open("voltar");
    menu(&mut window, "Checkpoints", RESTORE);
    click(&mut window, "Close");
    menu(&mut window, "Checkpoints", CREATE);
    assert!(has(&window, "Checkpoint saved. V0001"));
    assert!(!is_modified(&window));
    write(&mut window, "x");
    for (answer, expected) in [("Cancel", format!("x{A}")), ("Restore", A.to_string())] {
        menu(&mut window, "Checkpoints", RESTORE);
        button(&mut window, "Restore");
        assert!(has(&window, "losing any unsaved changes"));
        button(&mut window, answer);
        assert_eq!(text(&window, "a.xhtml"), expected);
    }
    // The tab stays, with the text of then, and the file on disk waits.
    assert_eq!(window.get_by_role(Role::MultilineTextInput).value().unwrap(), A);
    assert!(is_modified(&window));
    assert_eq!(sample.text("a.xhtml"), A);
}

#[test]
fn what_changed_since_a_checkpoint_is_shown() {
    let (_sample, _folder, mut window) = open("comparar");
    menu(&mut window, "Checkpoints", CREATE);
    menu(&mut window, "Checkpoints", COMPARE);
    button(&mut window, "Compare");
    window.get_by_label("No differences were found.");
    button(&mut window, "Cancel");
    look_for(&mut window, "branco", "preto");
    press(&mut window, CTRL_ALT, Key::A);
    menu(&mut window, "Checkpoints", COMPARE);
    button(&mut window, "Compare");
    window.get_by_label("Results of Comparison");
    window.get_by_label("Modified since Checkpoint (1)");
    assert!(!has(&window, "Files Only in"));
    window.get_by_label("<p class='lance'>o rei branco</p>");
    window.get_by_label("<p class='lance'>o rei preto</p>");
    window.get_by_label("1 / 1");
    button(&mut window, "Next Change");
    button(&mut window, "Close");
    assert!(!has(&window, "Results of Comparison"));
}

#[test]
fn a_checkpoint_is_described_and_all_are_removed() {
    let (_sample, folder, mut window) = open("descrever");
    menu(&mut window, "Checkpoints", MANAGE);
    assert!(!has(&window, "Finais"));
    button(&mut window, "Close");
    menu(&mut window, "Checkpoints", CREATE);
    menu(&mut window, "Checkpoints", CREATE);
    menu(&mut window, "Checkpoints", DESCRIBE);
    row(&mut window, "First Tag");
    window.get_by_role_and_label(Role::TextInput, "Description").focus();
    window.run();
    press(&mut window, CTRL, Key::A);
    window.event(Event::Text("antes da revisão".into()));
    window.run();
    button(&mut window, "OK");
    assert!(has(&window, "Description successfully updated"));
    menu(&mut window, "Checkpoints", "Show Log of Checkpoints");
    let log = window.get_by_role_and_label(Role::MultilineTextInput, "Repository Log");
    assert!(log.value().unwrap().contains("antes da revisão"));
    button(&mut window, "Close");

    menu(&mut window, "Checkpoints", MANAGE);
    row(&mut window, "Finais");
    button(&mut window, "Show Log");
    assert!(has(&window, "Repository Log"));
    button(&mut window, "Back");
    let kept = folder.0.join("repo/epub_0a1b2c3d-0000-4000-8000-00000000000f");
    for (answer, stays) in [("Cancel", true), ("Remove", false)] {
        button(&mut window, "Remove All");
        assert!(has(&window, "This action cannot be reversed."));
        window.get_all_by_role_and_label(Role::Button, answer).last().unwrap().click();
        window.run();
        assert_eq!((kept.exists(), has(&window, "V0002")), (stays, stays), "{answer}");
    }
}

#[test]
fn a_report_is_filtered_saved_and_leads_to_the_text() {
    let (_sample, folder, mut window) = open("relatorio");
    window.key_press_modifiers(CTRL | SHIFT, Key::R);
    settle(&mut window);
    wait(&mut window, "the files", |window| has(window, "Total: 5"));
    report(&mut window, "All Files", "Classes in HTML Files");
    wait(&mut window, "the classes", |window| has(window, "lance"));
    report(&mut window, "Classes in HTML Files", "Styles in CSS Files");
    wait(&mut window, "the styles", |window| has(window, "Total: 2"));
    window.get_by_role_and_label(Role::TextInput, "Filter").focus();
    window.run();
    window.event(Event::Text(".sem".into()));
    window.run();
    assert!(has(&window, "Total: 1"));
    let table = folder.0.join("tabela.csv");
    answer(&mut window, &table);
    button(&mut window, "Save Report...");
    let written = std::fs::read_to_string(&table).unwrap();
    assert!(written.lines().count() == 2 && written.contains("\".sem\""), "{written}");
    row(&mut window, ".sem");
    button(&mut window, "Go");
    assert!(!has(&window, "Total:"));
    assert_at(&window, 2, 1);
}

#[test]
fn what_no_file_uses_is_deleted_after_asking() {
    let (_sample, _folder, mut window) = open("sem-uso");
    menu(&mut window, "Tools", "Delete Unused Stylesheet Selectors...");
    assert!(has(&window, ".sem"));
    button(&mut window, "Delete");
    assert_eq!(text(&window, "estilo.css").trim(), ".lance{color:red}");
    menu(&mut window, "Tools", "Delete Unused Stylesheet Selectors...");
    window.get_by_label("There are no unused stylesheet selectors.");
    button(&mut window, "Close");
    menu(&mut window, "Tools", "Delete Unused Media Files...");
    button(&mut window, "Delete");
    assert!(!window.state().book().unwrap().contains("f.png"));
}
