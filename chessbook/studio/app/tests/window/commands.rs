//! The commands of the menus of the files, of the view and of the help, and what
//! goes out of the book and comes back.

use std::ffi::OsString;

use chessbook_studio::prefs::Preferences;
use eframe::egui::OutputCommand;

use super::*;

fn has(window: &Window, label: &str) -> bool {
    window.query_all_by_label(label).next().is_some()
}

/// Chooses in a menu inside a menu.
fn submenu(window: &mut Window, title: &str, inner: &str, label: &str) {
    button(window, title);
    window.get_all_by_label_contains(inner).last().unwrap().click();
    window.run();
    window.get_all_by_label_contains(label).last().unwrap().click();
    window.run();
}

fn fill(window: &mut Window, label: &str, text: &str) {
    window.get_by_role_and_label(Role::TextInput, label).focus();
    window.run();
    press(window, CTRL, Key::A);
    window.event(Event::Text(text.into()));
    window.run();
}

/// Programs that were started, with what they were told.
type Started = Rc<RefCell<Vec<(PathBuf, Vec<OsString>)>>>;

/// Has the program tell which others it starts, and start none.
fn listen(window: &mut Window) -> Started {
    let started = Started::default();
    let heard = started.clone();
    window.state_mut().launch = Box::new(move |program, arguments| {
        heard.borrow_mut().push((program.to_path_buf(), arguments.to_vec()));
        Ok(())
    });
    started
}

/// Writes a file as a program would some time later.
fn write_later(path: &Path, text: &str) {
    let written = std::fs::metadata(path).unwrap().modified().unwrap();
    std::fs::write(path, text).unwrap();
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(written + std::time::Duration::from_secs(9)).unwrap();
}

/// Lets some seconds go by.
fn wait(window: &mut Window, seconds: f64) {
    let now = window.ctx.input(|input| input.time);
    window.input_mut().time = Some(now + seconds);
    window.run();
}

#[test]
fn every_menu_fits_in_the_window() {
    let sample = Sample::new("menus");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    for title in [
        "File",
        "Edit",
        "Insert",
        "Format",
        "Search",
        "Book",
        "Tools",
        "Checkpoints",
        "Plugins",
        "Automation",
        "Chess",
        "View",
        "Help",
    ] {
        button(&mut window, title);
        let entries = window.get_all_by_role(Role::Button);
        let entries = entries.chain(window.query_all_by_role(Role::CheckBox));
        let bottoms = entries.map(|node| node.rect().bottom());
        let bottom = bottoms.fold(0.0, f32::max);
        assert!(bottom < 700.0, "{title}: {bottom}");
        press(&mut window, NONE, Key::Escape);
    }
}

#[test]
fn a_copy_is_saved_and_the_book_goes_on_as_it_was() {
    let (sample, copy) = (Sample::new("original"), Sample::new("copia"));
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "x");
    let asked = Rc::new(RefCell::new(PathBuf::new()));
    let (heard, place) = (asked.clone(), copy.0.clone());
    window.state_mut().ask = Box::new(move |_, ask| {
        if let chessbook_studio::Ask::SaveAs(path) = ask {
            *heard.borrow_mut() = path.to_path_buf();
        }
        vec![place.clone()]
    });
    menu(&mut window, "File", "Save A Copy...");
    let name = asked.borrow().file_name().unwrap().to_string_lossy().into_owned();
    assert!(name.ends_with("-original_copy.epub"), "{name}");
    assert_eq!(
        (copy.text("a.xhtml"), sample.text("a.xhtml")),
        ("x<p>a</p>".into(), "<p>a</p>".into())
    );
    assert!(is_modified(&window));
    press(&mut window, CTRL, Key::S);
    assert_eq!(sample.text("a.xhtml"), "x<p>a</p>");
}

#[test]
fn a_book_is_closed_and_opened_again_from_the_last_ones() {
    let (sample, other) = (Sample::new("ultimo"), Sample::new("penultimo"));
    let mut window = window(Some(&other.0));
    window.state_mut().open(&sample.0);
    window.run();
    click(&mut window, "a.xhtml");
    write(&mut window, "x");
    press(&mut window, Modifiers::COMMAND | SHIFT, Key::W);
    click(&mut window, "Cancel");
    assert!(is_modified(&window));
    press(&mut window, Modifiers::COMMAND | SHIFT, Key::W);
    click(&mut window, "Don't Save");
    assert!(window.state().book().is_none());
    let name = sample.0.file_name().unwrap().to_string_lossy().into_owned();
    submenu(&mut window, "File", "Open Recent", &name);
    assert_eq!(text(&window, "a.xhtml"), "<p>a</p>");
    // One that is gone is not offered twice.
    let gone = other.0.file_name().unwrap().to_string_lossy().into_owned();
    std::fs::remove_file(&other.0).unwrap();
    submenu(&mut window, "File", "Open Recent", &gone);
    window.get_by_label_contains("is no longer there.");
    button(&mut window, "Close");
    button(&mut window, "File");
    window.get_by_label_contains("Open Recent").click();
    window.run();
    assert!(!has(&window, &gone) && has(&window, &name));
}

#[test]
fn the_keys_go_from_tab_to_tab_and_from_file_to_file() {
    let sample = Sample::with("abas", "<p>do a</p>", "<p>o b</p>");
    let mut window = window(Some(&sample.0));
    let columns = |window: &mut Window| {
        press(window, CTRL, Key::End);
        window.get_by_label_contains("Line 1, column").value().unwrap_or_default();
        has(window, "Line 1, column 12")
    };
    click(&mut window, "b.xhtml");
    assert!(!columns(&mut window));
    // The order is the one of reading: b, a.
    press(&mut window, Modifiers::ALT, Key::PageDown);
    assert!(columns(&mut window));
    press(&mut window, Modifiers::ALT, Key::PageDown);
    assert!(columns(&mut window), "there is no other after it");
    press(&mut window, CTRL, Key::PageDown);
    assert!(!columns(&mut window), "the tabs go round");
    press(&mut window, CTRL, Key::PageUp);
    assert!(columns(&mut window));
    press(&mut window, CTRL_ALT, Key::W);
    assert_eq!(window.query_all_by_label("×").count(), 1);
    press(&mut window, Modifiers::ALT, Key::PageUp);
    assert!(!columns(&mut window));
}

#[test]
fn the_source_the_pictures_and_the_page_have_sizes_of_their_own() {
    let folder = Folder::new("zoom");
    let sample = Sample::with("zoom", &"<p>a</p>\n".repeat(99), "<p>b</p>");
    let mut window = window(Some(&sample.0));
    let picture = folder.0.join("foto.png");
    image::RgbaImage::new(40, 20).save(&picture).unwrap();
    answer(&mut window, &picture);
    menu(&mut window, "Book", "Add Existing Files...");
    pick(&mut window, "foto.png", NONE);
    assert!(has(&window, "40 × 20 (100%)"));
    press(&mut window, CTRL, Key::Equals);
    // The one of the numbers, or with Shift.
    press(&mut window, CTRL, Key::Plus);
    assert!(has(&window, "40 × 20 (120%)"));
    press(&mut window, CTRL, Key::Minus);
    assert!(has(&window, "40 × 20 (110%)"));
    click(&mut window, "a.xhtml");
    let line = |window: &mut Window| {
        let place = window.get_by_role(Role::MultilineTextInput).rect().center();
        for pressed in [true, false] {
            window.event(Event::PointerMoved(place));
            let button = PointerButton::Primary;
            window.event(Event::PointerButton { pos: place, button, pressed, modifiers: NONE });
        }
        window.run();
        let label = window.get_by_label_contains("Line ");
        let label = label.accesskit_node().label().or(label.value()).unwrap();
        label.split([' ', ',']).nth(1).unwrap().parse::<usize>().unwrap()
    };
    let usual = line(&mut window);
    for _ in 0..10 {
        press(&mut window, CTRL, Key::Equals);
    }
    let large = line(&mut window);
    assert!(large * 3 < usual * 2, "{large} of {usual}");
    for shown in ["110%", "120%", "130%"] {
        button(&mut window, "Make the page larger");
        assert!(has(&window, &format!("Page in its own size ({shown})")));
    }
    button(&mut window, "Page in its own size (130%)");
    assert!(has(&window, "Page in its own size (100%)"));
    choose_in(&mut window, "View", "Zoom Reset");
    assert_eq!(line(&mut window), usual);
    pick(&mut window, "foto.png", NONE);
    assert!(has(&window, "40 × 20 (110%)"));
}

#[test]
fn what_was_copied_before_is_pasted_again() {
    let sample = Sample::with("copiar", "<p>um dois</p>", "<p>b</p>");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "");
    window.event(Event::Paste("de fora".into()));
    window.run();
    press(&mut window, CTRL, Key::A);
    window.event(Event::Copy);
    window.run();
    press(&mut window, CTRL_ALT, Key::V);
    assert!(has(&window, "0: de fora<p>um dois</p>") && has(&window, "1: de fora"));
    press(&mut window, NONE, Key::Num1);
    assert_eq!(text(&window, "a.xhtml"), "de fora");
    press(&mut window, CTRL_ALT, Key::V);
    // The one pasted last comes first now.
    assert!(has(&window, "0: de fora"));
    press(&mut window, NONE, Key::Delete);
    assert!(has(&window, "0: de fora<p>um dois</p>"));
    press(&mut window, NONE, Key::Escape);
    press(&mut window, CTRL_ALT, Key::V);
    assert!(!has(&window, "1: de fora"));
}

#[test]
fn the_clips_have_a_panel() {
    let folder = Folder::new("recortes");
    folder.write(
        "sigil_clips_v6.ini",
        "[clip_entries]\n1\\Name=Grupo/\n2\\Name=Grupo/Negrito\n2\\Text=<b>\\\\1</b>\n\
         3\\Name=Linha\n3\\Text=<hr/>\nsize=3\n",
    );
    let sample = Sample::new("painel");
    let mut window = window(Some(&sample.0));
    window.state_mut().set_user_folder(&folder.0);
    click(&mut window, "a.xhtml");
    write(&mut window, "");
    menu(&mut window, "View", "Focus on Clips Window");
    button(&mut window, "Linha");
    assert_eq!(text(&window, "a.xhtml"), "<hr/><p>a</p>");
    fill(&mut window, "Filter", "NEGR");
    assert!(!has(&window, "Linha"));
    button(&mut window, "Negrito");
    assert_eq!(text(&window, "a.xhtml"), "<hr/><b></b><p>a</p>");
}

#[test]
fn another_program_changes_a_file_of_the_book() {
    let sample = Sample::new("fora");
    let mut window = window(Some(&sample.0));
    let started = listen(&mut window);
    click(&mut window, "a.xhtml");
    let program = std::env::current_exe().unwrap();
    answer(&mut window, &program);
    submenu(&mut window, "Book", "Open With", "Other Application...");
    let (own, arguments) = started.borrow()[0].clone();
    assert_eq!((own, arguments.len()), (program.clone(), 1));
    let file = PathBuf::from(&arguments[0]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "<p>a</p>");
    assert!(file.with_file_name("b.xhtml").is_file(), "the files beside it are there");
    write_later(&file, "<p>de fora</p>");
    // It may still be writing the first time.
    wait(&mut window, 2.0);
    wait(&mut window, 2.0);
    assert_eq!(text(&window, "a.xhtml"), "<p>de fora</p>");
    assert!(has(&window, "Changed by another program: a.xhtml") && is_modified(&window));
    write(&mut window, "");
    press(&mut window, CTRL, Key::Z);
    assert_eq!(text(&window, "a.xhtml"), "<p>a</p>");
    // Saving takes what was written a moment ago.
    write_later(&file, "<p>no fim</p>");
    press(&mut window, CTRL, Key::S);
    assert_eq!(sample.text("a.xhtml"), "<p>no fim</p>");
    // The program is offered from now on.
    window.state_mut().ask = Box::new(|_, _| Vec::new());
    let name = program.file_stem().unwrap().to_string_lossy().into_owned();
    submenu(&mut window, "Book", "Open With", &name);
    assert_eq!(started.borrow().len(), 2);
    submenu(&mut window, "Book", "Open With", "Clear Editor List");
    button(&mut window, "Book");
    window.get_all_by_label_contains("Open With").last().unwrap().click();
    window.run();
    assert!(!has(&window, &name));
}

#[test]
fn a_chapter_goes_to_the_editor_of_the_preferences() {
    let folder = Folder::new("pageedit");
    let sample = Sample::new("externo");
    let mut window = window(Some(&sample.0));
    let started = listen(&mut window);
    click(&mut window, "a.xhtml");
    press(&mut window, NONE, Key::F2);
    assert!(has(&window, "No External Xhtml Editor has been specified:  See Preferences"));
    folder.write("PageEdit.exe", "");
    let program = folder.0.join("PageEdit.exe");
    let chapter_editor = program.to_string_lossy().into_owned();
    window.state_mut().adopt(Preferences { chapter_editor, ..Preferences::default() });
    write(&mut window, "é");
    press(&mut window, NONE, Key::F2);
    assert!(has(&window, "Executing PageEdit Xhtml Editor"));
    let arguments = started.borrow()[0].1.clone();
    assert!(arguments[0].to_string_lossy().ends_with("livro.opf"), "{arguments:?}");
    // `a.xhtml` is the second to be read, and the cursor is after a letter.
    assert_eq!(arguments[1..], ["1", "1"].map(OsString::from));
    click(&mut window, "Styles (1)");
    click(&mut window, "estilo.css");
    press(&mut window, NONE, Key::F2);
    assert!(has(&window, "PageEdit XHtml Editor works only on Html/OPF Resources"));
    assert_eq!(started.borrow().len(), 1);
}

#[test]
fn files_are_written_out_of_the_book() {
    let folder = Folder::new("saida");
    let sample = Sample::new("partes");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    answer(&mut window, &folder.0.join("sozinho.html"));
    menu(&mut window, "Book", "Save Files As...");
    assert_eq!(folder.read("sozinho.html"), "<p>a</p>");
    folder.write("b.xhtml", "de antes");
    menu(&mut window, "Book", "Select All");
    answer(&mut window, &folder.0);
    menu(&mut window, "Book", "Save Files As...");
    button(&mut window, "Cancel");
    assert_eq!(folder.read("b.xhtml"), "de antes");
    menu(&mut window, "Book", "Save Files As...");
    button(&mut window, "Replace");
    assert_eq!(
        (folder.read("a.xhtml"), folder.read("b.xhtml")),
        ("<p>a</p>".into(), "<p>b</p>".into())
    );
    assert!(has(&window, "Files saved: 2"));
}

#[test]
fn an_expression_renames_the_files() {
    let sample = Sample::with("nomes", "<p><a href='b.xhtml'>x</a></p>", "<p>b</p>");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    menu(&mut window, "Book", "Select All");
    menu(&mut window, "Book", "RegEx Rename...");
    fill(&mut window, "Find", r"^(\w)\.");
    fill(&mut window, "Replace", r"cap-\1.");
    assert!(has(&window, "cap-a.xhtml") && has(&window, "cap-b.xhtml"));
    button(&mut window, "OK");
    assert_eq!(text(&window, "cap-a.xhtml"), "<p><a href='cap-b.xhtml'>x</a></p>");
    // Two files cannot get the same name.
    menu(&mut window, "Book", "RegEx Rename...");
    fill(&mut window, "Find", "cap-.");
    fill(&mut window, "Replace", "cap");
    button(&mut window, "OK");
    assert!(window.state().book().unwrap().contains("cap-a.xhtml"));
    window.get_by_role_and_label(Role::TextInput, "Find");
}

#[test]
fn an_element_and_a_clip_say_what_they_are_for() {
    let sample = Sample::with(
        "papel",
        "<html><body><section><p>a</p></section></body></html>",
        "<html><body><p>[1]</p></body></html>",
    );
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    write(&mut window, "");
    (0.."<html><body><".len()).for_each(|_| press(&mut window, NONE, Key::ArrowRight));
    menu(&mut window, "Insert", "Role...");
    assert!(has(&window, "What the element <section> is for:") && !has(&window, "Subtitle"));
    button(&mut window, "Chapter");
    button(&mut window, "OK");
    let expected = "<section epub:type=\"chapter\" role=\"doc-chapter\"><p>a</p></section>";
    assert!(text(&window, "a.xhtml").contains(expected));
    click(&mut window, "b.xhtml");
    look_for(&mut window, "[1]", "");
    press(&mut window, CTRL, Key::G);
    menu(&mut window, "Insert", "Aria Clip...");
    button(&mut window, "Reference to Footnote");
    button(&mut window, "OK");
    let new = text(&window, "b.xhtml");
    assert!(
        new.contains("<p><a id=\"ref_fn1\" href=\"#fn1\"") && new.contains(">[1]</a></p>"),
        "{new}"
    );
}

#[test]
fn a_search_keeps_to_the_file_or_begins_again() {
    let sample = Sample::with("aqui", "<p>x x</p>", "<p>x</p>");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    look_for(&mut window, "x", "y");
    choose(&mut window, "Current File", "All HTML Files");
    submenu(&mut window, "Search", "Current File", "Count All In File");
    assert!(has(&window, "Matches found: 2"));
    write(&mut window, "");
    menu(&mut window, "Search", "Restart Current Search");
    assert!(has(&window, "Search will restart"));
    // `b.xhtml` is the first to be read.
    press(&mut window, CTRL, Key::G);
    assert_at(&window, 1, 5);
    press(&mut window, CTRL, Key::R);
    assert_eq!(
        (text(&window, "a.xhtml"), text(&window, "b.xhtml")),
        ("<p>x x</p>".into(), "<p>y</p>".into())
    );
    menu(&mut window, "Search", "Hide Find & Replace...");
    assert!(window.query_by_role_and_label(Role::TextInput, "Replace").is_none());
}

#[test]
fn a_new_book_is_as_the_user_drew_it() {
    let folder = Folder::new("desenho");
    folder.write("user-template3.xhtml", "<html><body><h1>Meu começo</h1></body></html>");
    let mut window = window(None);
    window.state_mut().set_user_folder(&folder.0);
    menu(&mut window, "File", "Create a Custom Empty Epub");
    button(&mut window, "Text/");
    fill(&mut window, "Name", "Partes");
    button(&mut window, "Rename");
    click(&mut window, "Every new book is to be like this");
    button(&mut window, "OK");
    let paths = |window: &Window| -> Vec<String> {
        window.state().book().unwrap().paths().map(str::to_string).collect()
    };
    let chapter = "OEBPS/Partes/Section0001.xhtml";
    assert!(paths(&window).contains(&chapter.to_string()), "{:?}", paths(&window));
    assert!(text(&window, chapter).contains("<h1>Meu começo</h1>"));
    assert!(folder.read("sigil_empty_epub.ini").contains("OEBPS/Partes/marker.xhtml"));
    press(&mut window, CTRL, Key::N);
    assert!(paths(&window).contains(&chapter.to_string()));
    menu(&mut window, "Book", "Add Blank HTML File");
    let new = paths(&window).into_iter().find(|path| path.ends_with("Section0002.xhtml")).unwrap();
    assert!(new.starts_with("OEBPS/Partes/") && text(&window, &new).contains("Meu começo"));
}

#[test]
fn the_package_gets_the_names_of_the_files() {
    let sample = Sample::new("ids");
    let mut window = window(Some(&sample.0));
    submenu(&mut window, "Tools", "Names, IDs and Types", "Rebase OPF Manifest IDs");
    assert!(has(&window, "OPF Manifest IDs Rebased."));
    let opf = text(&window, "livro.opf");
    assert!(
        opf.contains("<itemref idref='b.xhtml'/>") || opf.contains("<itemref idref=\"b.xhtml\"/>"),
        "{opf}"
    );
}

#[test]
fn the_help_is_a_page_or_a_few_words() {
    let mut window = window(None);
    let (key, pressed, repeat) = (Key::F1, true, false);
    let event = Event::Key { key, physical_key: None, pressed, repeat, modifiers: NONE };
    window.input_mut().events.push(event);
    window.step();
    let commands = &window.output().platform_output.commands;
    let is_guide = |command: &OutputCommand| matches!(command, OutputCommand::OpenUrl(to) if to.url.ends_with("sigil-ebook.com/sigil/guide"));
    assert!(commands.iter().any(is_guide), "{commands:?}");
    menu(&mut window, "Help", "About...");
    window.get_by_label_contains("GNU General Public License");
}
