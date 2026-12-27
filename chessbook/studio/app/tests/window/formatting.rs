//! What formats the text and puts things in it, and the saved searches.

use super::*;

/// Where the user keeps the clips and the searches, which goes away with the
/// test.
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

const CLIPS: &str = "sigil_clips_v6.ini";
const SEARCHES: &str = "sigil_searches_v6.ini";

/// The window with a.xhtml open, whose body is this.
fn open(name: &str, body: &str) -> (Sample, Window) {
    let sample = Sample::with(name, &format!("<html><body>{body}</body></html>"), "<p>b</p>");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    (sample, window)
}

fn body(window: &Window) -> String {
    let text = text(window, "a.xhtml");
    let text = text.strip_prefix("<html><body>").unwrap();
    text.strip_suffix("</body></html>").unwrap().to_string()
}

/// Selects this in the open file.
fn select(window: &mut Window, text: &str) {
    look_for(window, text, "");
    press(window, CTRL, Key::G);
    press(window, NONE, Key::Escape);
}

fn menu(window: &mut Window, title: &str, label: &str) {
    button(window, title);
    // Some have a button too, which is drawn before.
    window.get_all_by_role_and_label(Role::Button, label).last().unwrap().click();
    window.run();
}

#[test]
fn the_text_is_formatted_with_keys_and_with_buttons() {
    let (_sample, mut window) = open("formatar", "<p>um rei só</p>");
    select(&mut window, "rei");
    press(&mut window, CTRL, Key::B);
    assert_eq!(body(&window), "<p>um <b>rei</b> só</p>");
    press(&mut window, CTRL, Key::B);
    button(&mut window, "Superscript");
    assert_eq!(body(&window), "<p>um <sup>rei</sup> só</p>");
    press(&mut window, CTRL, Key::Z);
    press(&mut window, CTRL, Key::Num2);
    press(&mut window, CTRL, Key::E);
    assert_eq!(body(&window), "<h2 style=\"text-align: center;\">um rei só</h2>");
    press(&mut window, CTRL_ALT, Key::U);
    assert_eq!(body(&window), "<h2 style=\"text-align: center;\">um REI só</h2>");
    press(&mut window, CTRL, Key::Num7);
    button(&mut window, "Bulleted List");
    assert!(body(&window).starts_with("<ul>"), "{}", body(&window));
    // Each is one to undo, and all give back what there was.
    for _ in 0..5 {
        press(&mut window, CTRL, Key::Z);
    }
    assert_eq!(body(&window), "<p>um rei só</p>");
}

#[test]
fn what_cannot_be_formatted_says_so() {
    let (_sample, mut window) = open("recusar", "<p>a</p><p>b</p>");
    select(&mut window, "a</p><p>b");
    press(&mut window, CTRL, Key::I);
    window.get_by_label("That cannot be done at this position.");
    assert!(!window.state().book().unwrap().is_modified());
}

#[test]
fn a_tag_is_closed_and_an_id_and_a_link_are_given() {
    let (_sample, mut window) = open("marcar", "<p>um <i>rei</p>");
    select(&mut window, "rei");
    press(&mut window, NONE, Key::ArrowRight);
    press(&mut window, CTRL, Key::Period);
    assert_eq!(body(&window), "<p>um <i>rei</i></p>");
    select(&mut window, "um");
    menu(&mut window, "Insert", "Link...");
    // The list of the files has one too.
    window.get_all_by_role_and_label(Role::Button, "b.xhtml").last().unwrap().click();
    window.run();
    button(&mut window, "OK");
    assert_eq!(body(&window), "<p><a href=\"b.xhtml\">um</a> <i>rei</i></p>");
    press(&mut window, CTRL, Key::Home);
    select(&mut window, "p>");
    press(&mut window, NONE, Key::ArrowLeft);
    menu(&mut window, "Insert", "ID...");
    window.event(Event::Text("1a".into()));
    window.run();
    button(&mut window, "OK");
    window.get_by_label_contains("ID is invalid");
    press(&mut window, CTRL, Key::A);
    window.event(Event::Text("a1".into()));
    window.run();
    press(&mut window, NONE, Key::Enter);
    assert_eq!(body(&window), "<p id=\"a1\"><a href=\"b.xhtml\">um</a> <i>rei</i></p>");
}

#[test]
fn a_link_is_followed_and_the_way_back_is_known() {
    let (_sample, mut window) = open("seguir", "<p>a</p><a href='b.xhtml'>b</a>");
    select(&mut window, "b.xhtml");
    press(&mut window, NONE, Key::F3);
    assert_eq!(window.get_by_role(Role::MultilineTextInput).value().unwrap(), "<p>b</p>");
    press(&mut window, CTRL, Key::Backslash);
    assert_at(&window, 1, 37);
    select(&mut window, ">a<");
    press(&mut window, NONE, Key::ArrowRight);
    press(&mut window, NONE, Key::F3);
    window.get_by_label_contains("You must be in an opening HTML tag");
}

#[test]
fn a_style_is_found_in_the_linked_sheet() {
    let files = [
        ("mimetype", "application/epub+zip"),
        ("livro.opf", OPF),
        (
            "a.xhtml",
            "<html><head><link rel='stylesheet' href='e.css'/></head><body><p class='x'>a</p></body></html>",
        ),
        ("b.xhtml", "<p>b</p>"),
        ("e.css", "p{}\n.x { color: red }"),
    ];
    let path = std::env::temp_dir().join(format!("studio-{}-estilo.epub", std::process::id()));
    write_epub(&path, &files.map(|(path, data)| (path.to_string(), data.as_bytes()))).unwrap();
    let sample = Sample(path);
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    select(&mut window, "class");
    press(&mut window, NONE, Key::F3);
    assert_at(&window, 2, 1);
    // A sheet has no tags: its rule changes.
    press(&mut window, NONE, Key::End);
    press(&mut window, NONE, Key::ArrowLeft);
    press(&mut window, CTRL, Key::B);
    assert!(text(&window, "e.css").contains("font-weight: bold"), "{}", text(&window, "e.css"));
}

#[test]
fn a_special_character_is_put_in_without_closing_the_window() {
    let (_sample, mut window) = open("sinais", "<p>a</p>");
    // The fonts of the system, which have them all, are only in a real window.
    window.ctx.set_missing_glyph_policy(eframe::egui::MissingGlyphPolicy::Tofu);
    select(&mut window, "a");
    menu(&mut window, "Insert", "Special Character...");
    for _ in 0..2 {
        button(&mut window, "em dash");
    }
    assert_eq!(body(&window), "<p>——</p>");
}

#[test]
fn a_picture_is_put_in_a_chapter() {
    let (_sample, mut window) = open("figura", "<p>a</p>");
    let folder = Folder::new("figuras");
    let picture = folder.0.join("um b.png");
    image::RgbaImage::new(3, 2).save(&picture).unwrap();
    window.state_mut().ask = Box::new(move |_, _| vec![picture.clone()]);
    select(&mut window, "a");
    press(&mut window, CTRL.plus(SHIFT), Key::I);
    button(&mut window, "Other File...");
    window.get_by_label("3 × 2");
    button(&mut window, "OK");
    let body = body(&window);
    assert!(body.starts_with("<p><img alt=\"um") && body.contains(".png\"/></p>"), "{body}");
}

#[test]
fn a_clip_is_written_and_pasted_around_the_selection() {
    let (_sample, mut window) = open("recorte", "<p>rei</p>");
    let folder = Folder::new("recortes");
    folder.write(
        CLIPS,
        "[clip_entries]\n1\\Name=G/dentro\n1\\Text=x\n2\\Name=um\n2\\Text=<q>\\\\1</q>\nsize=2\n",
    );
    window.state_mut().set_user_folder(&folder.0);
    select(&mut window, "rei");
    press(&mut window, CTRL_ALT, Key::Num1);
    assert_eq!(body(&window), "<p><q>rei</q></p>");
    press(&mut window, CTRL_ALT, Key::Num2);
    window.get_by_label("There is no clip with this number.");
    press(&mut window, CTRL_ALT, Key::C);
    button(&mut window, "um");
    window.get_by_role_and_label(Role::TextInput, "Name").focus();
    window.run();
    window.event(Event::Text("a ".into()));
    window.run();
    button(&mut window, "Move Up");
    button(&mut window, "OK");
    let written = folder.read(CLIPS);
    assert!(written.starts_with("[clip_entries]\nsize=2\n1\\Name="), "{written}");
    assert!(written.contains("1\\Text=<q>\\\\1</q>\n2\\Name=G/dentro\n"), "{written}");
}

#[test]
fn only_the_chosen_places_are_replaced() {
    let (_sample, mut window) = open("escolher", "<p>rei e rei e rei</p>");
    look_for(&mut window, "rei", "dama");
    button(&mut window, "Filter Replacements");
    window.get_by_label("Chosen: 3 of 3");
    let ticks: Vec<_> = window.get_all_by_role(Role::CheckBox).collect();
    // The first of them is for all.
    let second = ticks
        .iter()
        .filter(|it| it.accesskit_node().label().is_some_and(|it| it.contains("a.xhtml")))
        .nth(1);
    second.unwrap().click();
    window.run();
    window.get_by_label("Chosen: 2 of 3");
    window.get_all_by_role_and_label(Role::Button, "Replace").last().unwrap().click();
    window.run();
    assert_eq!(body(&window), "<p>dama e rei e dama</p>");
    window.get_by_label("Replacements made: 2");
}

#[test]
fn a_dry_run_changes_nothing_and_goes_to_a_place() {
    let (_sample, mut window) = open("ensaio", "<p>rei e rei</p>");
    look_for(&mut window, "rei", "dama");
    menu(&mut window, "Search", "Dry Run Replace All");
    let row = window
        .get_all_by_role(Role::Button)
        .rfind(|it| it.accesskit_node().label().is_some_and(|it| it.starts_with("a.xhtml, 1")));
    row.unwrap().click();
    window.run();
    button(&mut window, "Go");
    assert_eq!(body(&window), "<p>rei e rei</p>");
    assert_at(&window, 1, 25);
}

#[test]
fn a_search_is_saved_and_a_group_runs_in_its_order() {
    let (_sample, mut window) = open("salvar busca", "<p>rei</p>");
    let folder = Folder::new("buscas");
    folder.write(
        SEARCHES,
        "[search_entries]\n1\\Name=G/um\n1\\Find=rei\n1\\Replace=dama\n1\\Controls=NL DN CF\n\
         2\\Name=G/dois\n2\\Find=\"d(a)\"\n2\\Replace=\\\\1\n2\\Controls=RX WR DN AH\nsize=2\n",
    );
    window.state_mut().set_user_folder(&folder.0);
    look_for(&mut window, "p>", "");
    press(&mut window, CTRL_ALT, Key::F);
    button(&mut window, "G");
    window.get_all_by_role_and_label(Role::Button, "Replace All").last().unwrap().click();
    window.run();
    window.get_by_label_contains("Replacements made: 2");
    assert_eq!(body(&window), "<p>ama</p>");
    button(&mut window, "dois");
    button(&mut window, "Load Search");
    assert_eq!(window.get_by_role_and_label(Role::TextInput, "Find").value().unwrap(), "d(a)");
    // The present one gets a name and goes in the file with its options.
    button(&mut window, "Save Search");
    window.get_by_role_and_label(Role::TextInput, "Name").focus();
    window.run();
    press(&mut window, CTRL, Key::A);
    window.event(Event::Text("nova".into()));
    window.run();
    button(&mut window, "OK");
    let written = folder.read(SEARCHES);
    let new = "3\\Name=nova\n3\\Find=d(a)\n3\\Replace=\\\\1\n3\\Controls=RX WR DN AH\n";
    assert!(written.ends_with(new), "{written}");
}
