//! What looks into the files: links to style sheets, facts about each, the
//! pictures, the panel of the contents, and the menu of the source.

use eframe::egui::{Modifiers, OutputCommand, PointerButton};

use super::*;

const PAGE: &str = "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>a</title></head>\
    <body><h1 id=\"x\">Um</h1><p>dois\n<img src=\"I/f.png\" alt=\"\"/></p></body></html>";
const NCX: &str = "<ncx><head/><navMap><navPoint id='p' playOrder='7'><navLabel><text>Parte</text>\
    </navLabel><content src='a.xhtml'/><navPoint id='q' playOrder='7'><navLabel><text>Dentro</text>\
    </navLabel><content src='a.xhtml#x'/></navPoint></navPoint></navMap></ncx>";
const OPF_2: &str = "<package version='2.0'><manifest>\
    <item id='a' href='a.xhtml' media-type='application/xhtml+xml'/>\
    <item id='b' href='b.xhtml' media-type='application/xhtml+xml'/>\
    <item id='s' href='um.css' media-type='text/css'/>\
    <item id='t' href='dois.css' media-type='text/css'/>\
    <item id='f' href='I/f.png' media-type='image/png'/>\
    <item id='n' href='toc.ncx' media-type='application/x-dtbncx+xml'/></manifest>\
    <spine toc='n'><itemref idref='a'/><itemref idref='b'/></spine></package>";

/// Four by two, whose first pixel is red.
fn picture() -> Vec<u8> {
    let mut picture = image::RgbImage::new(4, 2);
    picture.put_pixel(0, 0, image::Rgb([255, 0, 0]));
    let mut data = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut data, image::ImageFormat::Png).unwrap();
    data.into_inner()
}

fn sample(name: &str) -> Sample {
    let path = std::env::temp_dir().join(format!("studio-{}-{name}.epub", std::process::id()));
    let (picture, second) = (picture(), PAGE.replace("Um", "Outro"));
    let files: [(&str, &[u8]); 8] = [
        ("mimetype", b"application/epub+zip"),
        ("livro.opf", OPF_2.as_bytes()),
        ("a.xhtml", PAGE.as_bytes()),
        ("b.xhtml", second.as_bytes()),
        ("um.css", b"p{}"),
        ("dois.css", b"p{}"),
        ("I/f.png", &picture),
        ("toc.ncx", NCX.as_bytes()),
    ];
    write_epub(&path, &files.map(|(path, data)| (path.to_string(), data))).unwrap();
    Sample(path)
}

fn has(window: &Window, label: &str) -> bool {
    window.query_all_by_label_contains(label).next().is_some()
}

/// The size of the picture as the book has it.
fn size(window: &Window) -> (u32, u32) {
    let data = window.state().book().unwrap().bytes("I/f.png").unwrap();
    let picture = image::load_from_memory(&data).unwrap();
    (picture.width(), picture.height())
}

fn open_picture(window: &mut Window) {
    window.get_by_label("Images (1)").click_accesskit();
    window.run();
    if !has(window, "f.png") {
        let request = window.get_by_label("Images (1)").rect().center();
        press_at(window, request, PointerButton::Primary);
    }
    click(window, "f.png");
}

fn press_at(window: &mut Window, pos: Pos2, button: PointerButton) {
    window.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        window.event(Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE });
    }
    window.run();
}

/// Opens the menu of the source.
fn menu_of_source(window: &mut Window) {
    let source = window.get_by_role(Role::MultilineTextInput).rect();
    press_at(window, source.center(), PointerButton::Secondary);
}

#[test]
fn style_sheets_are_linked_to_the_chapters_that_are_selected() {
    let sample = sample("vincular");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    pick(&mut window, "b.xhtml", CTRL);
    menu(&mut window, "Book", "Link Stylesheets...");
    window.get_by_label("Selected files: 2");
    // They come in the order of their names, and the last one touched moves.
    for sheet in ["um.css", "dois.css"] {
        window.get_by_role_and_label(Role::CheckBox, sheet).click();
        window.run();
    }
    button(&mut window, "Move Down");
    button(&mut window, "OK");
    for chapter in ["a.xhtml", "b.xhtml"] {
        let text = text(&window, chapter);
        let link = "<link href=\"um.css\" type=\"text/css\" rel=\"stylesheet\"/>";
        let (Some(first), Some(second)) = (text.find(link), text.find("href=\"dois.css\"")) else {
            panic!("{text}");
        };
        assert!(first < second, "{text}");
    }
    menu(&mut window, "Book", "Link Stylesheets...");
    button(&mut window, "Cancel");
    // There is no script to link to.
    button(&mut window, "Book");
    let entry = window.get_by_role_and_label(Role::Button, "Link Javascripts...");
    assert!(entry.accesskit_node().is_disabled());
}

#[test]
fn the_facts_of_a_chapter_and_of_a_picture_are_told() {
    let sample = sample("fatos");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    menu(&mut window, "Book", "Get Info...");
    for fact in ["Word Count: 3", "Linked Images: I/f.png", "Defined Ids: x", "Epub Version: 2.0"] {
        assert!(has(&window, fact), "{fact}");
    }
    button(&mut window, "Close");
    open_picture(&mut window);
    menu(&mut window, "Book", "Get Info...");
    for fact in ["Folder: I", "Description: 4 × 2 px Color", "Media Type: image/png"] {
        assert!(has(&window, fact), "{fact}");
    }
    assert!(has(&window, "a.xhtml\n    b.xhtml"));
}

#[test]
fn a_picture_is_turned_cut_and_undone() {
    let sample = sample("girar");
    let mut window = window(Some(&sample.0));
    open_picture(&mut window);
    button(&mut window, "Rotate Left");
    assert_eq!(size(&window), (2, 4));
    assert!(is_modified(&window) && has(&window, "2 × 4"));
    press(&mut window, CTRL, Key::Z);
    assert_eq!(size(&window), (4, 2));
    press(&mut window, CTRL, Key::Y);
    assert_eq!(size(&window), (2, 4));
    menu(&mut window, "Edit", "Undo");
    assert_eq!(*window.state().book().unwrap().bytes("I/f.png").unwrap(), picture()[..]);

    button(&mut window, "Crop");
    let place = window.get_by_role_and_label(Role::Image, "I/f.png").rect();
    let from = place.min + place.size() * 0.3;
    let to = place.max - place.size() * 0.01;
    window.event(Event::PointerMoved(from));
    window.event(Event::PointerButton {
        pos: from,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: NONE,
    });
    window.run();
    window.event(Event::PointerMoved(to));
    window.run();
    window.event(Event::PointerButton {
        pos: to,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: NONE,
    });
    window.run();
    button(&mut window, "Apply");
    assert_eq!(size(&window), (3, 2));

    // What is being chosen does not outlive the picture it is of.
    button(&mut window, "Crop");
    menu(&mut window, "Edit", "Undo");
    assert_eq!(size(&window), (4, 2));
    assert!(!has(&window, "Apply"));

    window.get_by_role_and_label(Role::Button, "Copy Image").click();
    window.step();
    let is_copy = |it: &OutputCommand| matches!(it, OutputCommand::CopyImage(_));
    assert!(window.output().platform_output.commands.iter().any(is_copy));
    window.run();
    window.get_by_label("Image copied.");
}

#[test]
fn an_entry_of_the_contents_takes_to_its_place() {
    let sample = sample("sumario");
    let mut window = window(Some(&sample.0));
    menu(&mut window, "View", "Focus on Table of Contents");
    click(&mut window, "Dentro");
    let column = PAGE.find("<h1").unwrap() + 1;
    assert_at(&window, 1, column);
    button(&mut window, "Collapse All");
    assert!(!has(&window, "Dentro"));
    button(&mut window, "Expand All");
    assert!(has(&window, "Dentro"));
}

#[test]
fn the_points_of_the_contents_are_numbered_again() {
    let sample = sample("numerar");
    let mut window = window(Some(&sample.0));
    button(&mut window, "Tools");
    window.get_by_label_contains("Names, IDs and Types").click();
    window.run();
    click(&mut window, "Renumber TOC Entries");
    let text = text(&window, "toc.ncx");
    assert!(text.contains("<navPoint id='navPoint-2' playOrder='2'>"), "{text}");
}

#[test]
fn the_menu_of_the_source_is_of_where_the_cursor_is() {
    let (sample, folder) = (sample("cursor"), Folder::new("cursor"));
    let mut window = window(Some(&sample.0));
    window.state_mut().set_user_folder(&folder.0);
    click(&mut window, "a.xhtml");
    menu_of_source(&mut window);
    assert!(!has(&window, "Open Tab For Image"));
    press(&mut window, NONE, Key::Escape);
    let is_tag = |text: String| text.starts_with("<img");
    let tag = window.get_by(|node| node.value().is_some_and(is_tag)).rect();
    press_at(&mut window, tag.min + vec2(80.0, 5.0), PointerButton::Secondary);
    click(&mut window, "View Image");
    assert!(has(&window, "View Image — f.png") && has(&window, "4 × 2"));
    let place = |window: &Window| window.get_by_role_and_label(Role::Image, "I/f.png").rect();
    let before = place(&window);
    for _ in 0..5 {
        window.step();
    }
    assert_eq!(place(&window), before);
}

#[test]
fn only_the_chapter_in_sight_is_mended() {
    let sample = Sample::with("reparar", "<p>a", "<p>b");
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    menu_of_source(&mut window);
    window.get_by_label_contains("Reformat HTML").click();
    window.run();
    click(&mut window, "Mend Code");
    assert!(text(&window, "a.xhtml").contains("<p>a</p>"));
    assert_eq!(text(&window, "b.xhtml"), "<p>b");
    press(&mut window, CTRL, Key::Z);
    assert_eq!(text(&window, "a.xhtml"), "<p>a");
}

#[test]
fn a_selected_text_becomes_a_clip() {
    let (sample, folder) = (Sample::new("recorte"), Folder::new("recorte"));
    let mut window = window(Some(&sample.0));
    window.state_mut().set_user_folder(&folder.0);
    click(&mut window, "a.xhtml");
    write(&mut window, "");
    press(&mut window, CTRL, Key::A);
    // The click of the menu would undo the selection elsewhere.
    let source = window.get_by_role(Role::MultilineTextInput).rect();
    press_at(&mut window, source.min + vec2(60.0, 10.0), PointerButton::Secondary);
    window.get_all_by_label_contains("Clips").last().unwrap().click();
    window.run();
    click(&mut window, "Add To Clips...");
    button(&mut window, "OK");
    let kept = folder.read("sigil_clips_v6.ini");
    assert!(kept.contains("<p>a</p>"), "{kept}");
}

#[test]
fn the_style_of_the_page_goes_from_one_to_the_next() {
    let (sample, folder) = (Sample::new("estilo"), Folder::new("estilo"));
    let mut window = window(Some(&sample.0));
    window.state_mut().set_user_folder(&folder.0);
    click(&mut window, "a.xhtml");
    menu(&mut window, "View", "Cycle Custom CSS");
    assert!(has(&window, "custom_preview_style.css to have it"));
    folder.write("custom_preview_style.css", "p{color:red}");
    folder.write("custom_preview_style_alt.css", "p{color:blue}");
    for said in [
        "Style of the page: custom_preview_style_alt.css",
        "The page has no style of yours.",
        "Style of the page: custom_preview_style.css",
    ] {
        menu(&mut window, "View", "Cycle Custom CSS");
        assert!(has(&window, said), "{said}");
    }
}
