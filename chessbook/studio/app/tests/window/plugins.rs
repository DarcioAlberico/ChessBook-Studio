//! Plugins, automation lists and functions in Python, run for real by the
//! launcher of Sigil that is in this repository.

use std::process::Command;

use super::chess::{has, settle, wait};
use super::*;

fn python() -> Command {
    Command::new(if cfg!(windows) { "python" } else { "python3" })
}

/// Whether there is a Python here to run anything.
fn has_python() -> bool {
    let done = python().args(["-c", "print(1)"]).output();
    let has_one = done.is_ok_and(|done| done.stdout.starts_with(b"1"));
    if !has_one {
        eprintln!("there is no Python here: the test does nothing");
    }
    has_one
}

/// What a plugin says of itself.
fn plugin(user: &Folder, name: &str, role: &str, more: &str, code: &str) {
    let folder = user.0.join("plugins").join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let about = format!(
        "<plugin><name>{name}</name><type>{role}</type><author>Ana</author>\
         <description>Faz {name}</description><engine>python3.4</engine>\
         <version>0.1</version>{more}</plugin>"
    );
    std::fs::write(folder.join("plugin.xml"), about).unwrap();
    std::fs::write(folder.join("plugin.py"), code).unwrap();
}

const PAGE: &str = "<html xmlns='http://www.w3.org/1999/xhtml'><head><title>t</title></head>\
                    <body><p>rei e4</p></body></html>";

struct Desk {
    sample: Sample,
    user: Folder,
    window: Window,
}

/// A window with a book, whose user has these plugins.
fn desk(name: &str, prepare: impl FnOnce(&Folder)) -> Option<Desk> {
    if !has_python() {
        return None;
    }
    let sample = Sample::with(name, PAGE, PAGE);
    let user = Folder::new(&format!("{name}-user"));
    prepare(&user);
    let mut window = window(Some(&sample.0));
    let sigil = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/Resource_Files");
    let studio = window.state_mut();
    studio.set_user_folder(&user.0);
    studio.set_sigil(&sigil.to_string_lossy(), "");
    window.run();
    Some(Desk { sample, user, window })
}

/// Clicks after which the window may not come to rest.
fn tap(window: &mut Window, label: &str) {
    window.get_all_by_role_and_label(Role::Button, label).last().unwrap().click();
    settle(window);
}

fn choose_plugin(window: &mut Window, role: &str, name: &str) {
    tap(window, "Plugins");
    window.get_all_by_label_contains(role).last().unwrap().click();
    settle(window);
    tap(window, name);
}

fn is_there(window: &Window, label: &str) -> bool {
    window.query_all_by_label(label).next().is_some()
}

/// What the dialog in front has to say.
fn message(window: &Window) -> String {
    let mut texts = window.query_all_by_role_and_label(Role::MultilineTextInput, "Message");
    texts.next().and_then(|text| text.value()).unwrap_or_default()
}

#[test]
fn a_plugin_changes_the_book_as_it_does_in_sigil() {
    let code = "def run(bk):\n\
                \tprint('lendo é', len(list(bk.text_iter())))\n\
                \tfor id, href in bk.text_iter():\n\
                \t\tbk.writefile(id, bk.readfile(id).replace('rei', 'Rei'))\n\
                \tbk.addfile('novo', 'novo.css', 'p{}', 'text/css')\n\
                \treturn 0\n";
    let Some(mut desk) = desk("plugin", |user| plugin(user, "Muda", "edit", "", code)) else {
        return;
    };
    let window = &mut desk.window;
    click(window, "a.xhtml");
    choose_plugin(window, "Edit", "Muda");
    assert!(has(window, "Faz Muda") && has(window, "Status: ready"));
    tap(window, "Run Plugin");
    wait(window, "the end", |window| has(window, "Status: finished"));
    assert!(message(window).contains("lendo é 2"), "{}", message(window));
    tap(window, "Close");
    assert!(text(window, "a.xhtml").contains("Rei e4") && is_modified(window));
    let editor = window.get_by_role(Role::MultilineTextInput).value().unwrap();
    assert!(editor.contains("Rei e4"), "the open tab has it too");
    let book = window.state().book().unwrap();
    let new = book.paths().find(|path| path.ends_with("novo.css")).unwrap();
    assert_eq!(book.text(new).unwrap(), "p{}");
    assert!(book.package().item(new).is_some());
    assert_eq!(desk.sample.text("a.xhtml"), PAGE, "nothing is saved by itself");
}

#[test]
fn a_plugin_that_fails_says_why_and_leaves_the_book_alone() {
    let code = "def run(bk):\n\tbk.writefile('a', 'x')\n\traise ValueError('peça torta')\n";
    let more = "<autostart>true</autostart>";
    let Some(mut desk) = desk("falha", |user| plugin(user, "Falha", "edit", more, code)) else {
        return;
    };
    let window = &mut desk.window;
    choose_plugin(window, "Edit", "Falha");
    wait(window, "the end", |window| has(window, "Status: failed"));
    assert!(message(window).contains("ValueError: peça torta"), "{}", message(window));
    tap(window, "Close");
    assert!(!is_modified(window));
}

#[test]
fn what_a_plugin_checks_is_listed() {
    let code = "def run(bk):\n\
                \tbk.add_result('error', 'a.xhtml', 1, 'nada <b> bom')\n\
                \tbk.add_extended_result('warning', 'b.xhtml', None, 5, 'aqui')\n\
                \treturn 0\n";
    let desk = desk("confere", |user| plugin(user, "Confere", "validation", "", code));
    let Some(mut desk) = desk else { return };
    let window = &mut desk.window;
    choose_plugin(window, "Validation", "Confere");
    tap(window, "Run Plugin");
    wait(window, "the list", |window| has(window, "Validation Results"));
    assert!(has(window, "Error, a.xhtml, 1, N/A, nada <b> bom"));
    window.get_by_label_contains("Warning, b.xhtml, N/A, 5, aqui").click();
    window.run();
    tap(window, "Go");
    assert_at(window, 1, 6);
}

#[test]
fn a_page_that_no_reader_can_show_is_asked_about() {
    let code = "def run(bk):\n\tbk.writefile('a', '<p>torto')\n\treturn 0\n";
    let more = "<autoclose>true</autoclose>";
    let Some(mut desk) = desk("torto", |user| plugin(user, "Entorta", "edit", more, code)) else {
        return;
    };
    let window = &mut desk.window;
    for (answer, now) in [("Cancel", PAGE), ("Continue", "<p>torto")] {
        choose_plugin(window, "Edit", "Entorta");
        tap(window, "Run Plugin");
        wait(window, "the doubt", |window| has(window, "Incorrect XHTML/XML Detected"));
        assert_eq!(text(window, "a.xhtml"), PAGE);
        tap(window, answer);
        assert!(!has(window, "Plugin Runner"));
        assert_eq!(text(window, "a.xhtml"), now);
    }
}

#[test]
fn a_plugin_makes_a_book_in_the_place_of_the_open_one() {
    let other = Sample::with("feito", "<p>outro</p>", "<p>livro</p>");
    let code = format!(
        "def run(bk):\n\
         \twith open(r'{}', 'rb') as f:\n\
         \t\tbk.addotherfile('livro.epub', f.read())\n\
         \treturn 0\n",
        other.0.display()
    );
    let Some(mut desk) = desk("entrada", |user| plugin(user, "Traz", "input", "", &code)) else {
        return;
    };
    let window = &mut desk.window;
    click(window, "a.xhtml");
    write(window, " ");
    choose_plugin(window, "Input", "Traz");
    tap(window, "Run Plugin");
    wait(window, "the doubt", |window| has(window, "will be completely replaced"));
    tap(window, "Continue");
    assert_eq!(text(window, "a.xhtml"), "<p>outro</p>");
    assert!(is_modified(window), "it is nowhere on disk yet");
    tap(window, "Close");
    assert!(
        has(window, "<p>outro</p>") || window.query_by_role(Role::MultilineTextInput).is_some()
    );
}

#[test]
fn a_plugin_stops_when_the_user_gives_up() {
    let Some(mut desk) = desk("para", |user| {
        let beats = user.0.join("vivo.txt").display().to_string();
        let code = format!(
            "import time\ndef run(bk):\n\topen(r'{beats}', 'w').write('.')\n\tprint('começou')\n\tfor _ in range(600):\n\
             \t\twith open(r'{beats}', 'a') as f:\n\t\t\tf.write('.')\n\
             \t\ttime.sleep(0.1)\n\treturn 0\n"
        );
        plugin(user, "Demora", "edit", "<autostart>true</autostart>", &code);
    }) else {
        return;
    };
    let window = &mut desk.window;
    choose_plugin(window, "Edit", "Demora");
    wait(window, "a word of it", |window| message(window).contains("começou"));
    tap(window, "Cancel");
    assert!(!has(window, "Plugin Runner"));
    // It has a while to go, and must not write any more.
    let pause = || std::thread::sleep(std::time::Duration::from_secs(1));
    let beats = || std::fs::read(desk.user.0.join("vivo.txt")).unwrap_or_default().len();
    pause();
    let last = beats();
    pause();
    assert!(last > 0);
    assert_eq!(beats(), last);
}

#[test]
fn a_list_does_its_steps_in_order() {
    let edit = "def run(bk):\n\
                \tprint(bk.using_automate(), bk.automate_parameter())\n\
                \tbk.writefile('a', bk.readfile('a').replace('rei', bk.automate_parameter()))\n\
                \treturn 0\n";
    let check = "def run(bk):\n\tbk.add_result('error', 'a.xhtml', 1, 'ruim')\n\treturn 0\n";
    let searches = "[search_entries]\nsize=1\n1\\Name=damas\n1\\Find=dama\n1\\Replace=torre\n\
                    1\\Controls=NL AH WR DN\n";
    let list = "# o que fazer\nSetPluginParameter  dama\nMuda\nRunSavedSearchReplaceAll damas\n\
                OnFailedRunSavedSearchReplaceAll nada\nConfere\nSetBookBrowserToAllCSS\nSave\n";
    let Some(mut desk) = desk("lista", |user| {
        plugin(user, "Muda", "edit", "", edit);
        plugin(user, "Confere", "validation", "", check);
        user.write("sigil_searches_v6.ini", searches);
        user.write("automateTudo.txt", list);
    }) else {
        return;
    };
    let window = &mut desk.window;
    for answer in ["Abort", "Ignore"] {
        tap(window, "Automation");
        tap(window, "Tudo");
        wait(window, "the question", |window| has(window, "Abort or Ignore?"));
        assert!(text(window, "a.xhtml").contains("torre e4"));
        tap(window, answer);
        wait(window, "the log", |window| has(window, "Automate Log"));
        let log = window.get_by_role_and_label(Role::MultilineTextInput, "Automate Log");
        let log = log.value().unwrap();
        let is_whole = answer == "Ignore";
        assert_eq!(log.contains("Automation List Completed"), is_whole, "{log}");
        assert_eq!(log.contains("Automation List Failed"), !is_whole, "{log}");
        assert!(log.contains("Conditional search did not run.") == !is_whole, "{log}");
        assert!(log.contains("ruim"), "{log}");
        tap(window, "Close");
        if !is_whole {
            assert!(is_modified(window));
            // The search finds nothing the second time.
            let list = list.replace("nada\n", "damas\n");
            desk.user.write("automateTudo.txt", &list);
        }
    }
    assert!(!is_modified(window));
    assert!(desk.sample.text("a.xhtml").contains("torre e4"));
}

#[test]
fn every_tool_of_a_list_works_on_a_new_book() {
    let (sample, user) = (Sample::new("ferramentas"), Folder::new("ferramentas-user"));
    let list = "MendHTML\nMendPrettifyHTML\nStandardizeEpub\nUseStandardFileExtensions\n\
                WellFormedCheckEpub\nGenerateTOC\nCreateHTMLTOC\nReformatCSSMultipleLines\n\
                ReformatCSSSingleLines\nGenerateNCXGuideFromNav\nRemoveNCXGuideFromEpub3\n\
                AddNavToSpine\nRemoveNavFromSpine\nAddNavToSpineNonLinear\n\
                UpdateManifestProperties\nSplitOnSGFSectionMarkers\nDeleteUnusedMedia\n\
                DeleteUnusedStyles\nSetBookBrowserToAllCSS\nSetBookBrowserToAllImages\n\
                SetBookBrowserToAllHTML\nSetBookBrowserToInitialSelection\nChessInsertDiagrams\nChessValidate\n\
                RepoCommit\nSave\n";
    user.write("automateTudo.txt", list);
    user.write("automateErrada.txt", "MendHTML\nNada\nSave\n");
    let mut window = window(None);
    window.state_mut().set_user_folder(&user.0);
    press(&mut window, CTRL, Key::N);
    let run = |window: &mut Window, name: &str| {
        tap(window, "Automation");
        tap(window, name);
        wait(window, "the log", |window| has(window, "Automate Log"));
        let log = window.get_by_role_and_label(Role::MultilineTextInput, "Automate Log");
        let log = log.value().unwrap();
        tap(window, "Close");
        log
    };
    let log = run(&mut window, "Errada");
    assert!(log.contains("Missing or unknown plugin or tool\nNada failed"), "{log}");
    assert!(log.ends_with("Automation List Failed") && !log.contains("Save"), "{log}");

    answer(&mut window, &sample.0);
    let log = run(&mut window, "Tudo");
    assert!(log.ends_with("Automation List Completed"), "{log}");
    assert!(log.contains("Nav added to OPF Spine with linear=\"no\""), "{log}");
    assert!(!is_modified(&window));
    let book = Book::open(&sample.0).unwrap();
    assert!(book.paths().any(|path| path.starts_with("OEBPS/Text/")));
    assert!(!book.paths().any(|path| path.ends_with(".ncx")));
}

#[test]
fn lists_are_made_and_plugins_come_and_go() {
    let Some(mut desk) = desk("gerencia", |user| {
        plugin(user, "Velha", "edit", "", "def run(bk):\n\treturn 0\n");
        user.write("sigil_v6.ini", "[user_preferences]\nplugin_user_map=, Velha\n");
    }) else {
        return;
    };
    let window = &mut desk.window;
    // The one Sigil has a button for has one here.
    assert!(is_there(window, "Velha"));

    let zip = desk.user.0.join("Nova_v1.zip");
    let about = "<plugin><name>Nova</name><type>output</type><engine>python3.4</engine></plugin>";
    let code = "import sys, zipfile\n\
                with zipfile.ZipFile(sys.argv[1], 'w') as z:\n\
                \tz.writestr('Nova/plugin.xml', sys.argv[2])\n\
                \tz.writestr('Nova/plugin.py', '')\n";
    let done = python().arg("-c").arg(code).arg(&zip).arg(about).status().unwrap();
    assert!(done.success());
    answer(window, &zip);
    menu(window, "Plugins", "Manage Plugins");
    button(window, "Add Plugin");
    assert!(desk.user.0.join("plugins/Nova/plugin.py").is_file());
    button(window, "Add Plugin");
    assert!(has(window, "A plugin by that name already exists"));
    window.get_by_label_contains("Velha, 0.1, Ana").click();
    window.run();
    button(window, "Remove Plugin");
    // The dialog behind has one too.
    tap(window, "Cancel");
    assert!(desk.user.0.join("plugins/Velha").is_dir());
    button(window, "Remove Plugin");
    button(window, "Remove");
    assert!(!desk.user.0.join("plugins/Velha").exists());
    button(window, "OK");

    menu(window, "Automation", "Manage Automation Lists");
    button(window, "New");
    window.get_by_role_and_label(Role::TextInput, "List Identifier").focus();
    window.run();
    window.event(Event::Text("meu livro".into()));
    window.run();
    button(window, "Apply");
    // There is a menu with this name.
    tap(window, "Edit");
    assert!(has(window, "Automate List Editor"));
    button(window, "OK");
    assert!(has(window, "Cannot save an empty automation list."));
    button(window, "Add");
    button(window, "OK");
    assert_eq!(desk.user.read("automatemeu_livro.txt"), "AddCover\n");
}

#[test]
fn a_function_of_the_user_makes_the_replacements() {
    let Some(mut desk) = desk("funcao", |_| ()) else { return };
    let window = &mut desk.window;
    click(window, "a.xhtml");
    look_for(window, "rei", "\\F<uppercase>");
    press(window, CTRL, Key::G);
    press(window, CTRL, Key::R);
    assert!(text(window, "a.xhtml").contains("REI e4"));
    window.get_by_role(Role::MultilineTextInput).focus();
    window.run();
    press(window, CTRL, Key::Z);
    assert!(text(window, "a.xhtml").contains("rei e4"));
    choose(window, "Current File", "All HTML Files");
    press(window, CTRL_ALT, Key::A);
    assert!(has(window, "Replacements made: 2"));
    assert!(text(window, "b.xhtml").contains("REI e4"));

    button(window, "Python Function Replace");
    button(window, "New");
    window.get_by_role_and_label(Role::TextInput, "Input Function Name").focus();
    window.run();
    window.event(Event::Text("nota".into()));
    window.run();
    button(window, "Add");
    button(window, "Use");
    assert!(desk.user.read("replace_functions.json").contains("\"nota\""));
    let field = window.get_by_role_and_label(Role::TextInput, "Replace");
    assert_eq!(field.value().unwrap(), "\\F<nota>");
}

#[test]
fn the_files_go_where_sigil_would_have_them() {
    let sample = Sample::with("reestrutura", PAGE, PAGE);
    let mut window = window(Some(&sample.0));
    click(&mut window, "a.xhtml");
    let paths = |window: &Window| -> Vec<String> {
        window.state().book().unwrap().paths().map(str::to_string).collect()
    };
    let before = paths(&window);
    button(&mut window, "Tools");
    button(&mut window, "Names, IDs and Types");
    button(&mut window, "Restructure Epub to Sigil Norm");
    button(&mut window, "Cancel");
    assert_eq!(paths(&window), before);
    button(&mut window, "Tools");
    button(&mut window, "Names, IDs and Types");
    button(&mut window, "Restructure Epub to Sigil Norm");
    button(&mut window, "Continue");
    assert!(has(&window, "Restructure completed."));
    assert!(paths(&window).contains(&"OEBPS/Text/a.xhtml".to_string()), "{:?}", paths(&window));
    // The open tab followed its file.
    write(&mut window, " ");
    assert!(text(&window, "OEBPS/Text/a.xhtml").starts_with(' '));
}

/// Copies a folder that has no others in it.
#[test]
fn a_plugin_that_came_with_the_program_runs_and_stays() {
    let said = "def run(bk):\n    print('vim junto')\n    return 0\n";
    let program = Folder::new("vemjunto-programa");
    plugin(&program, "Junto", "edit", "", said);
    let Some(mut desk) = desk("vemjunto", |user| plugin(user, "Meu", "edit", "", said)) else {
        return;
    };
    let window = &mut desk.window;
    window.state_mut().set_program_folder(&program.0);
    window.run();
    menu(window, "Plugins", "Manage Plugins");
    let is_offered = |window: &Window| {
        let button = window.get_by_role_and_label(Role::Button, "Remove Plugin");
        !button.accesskit_node().is_disabled()
    };
    window.get_by_label_contains("Junto, 0.1, Ana").click();
    window.run();
    assert!(!is_offered(window));
    window.get_by_label_contains("Meu, 0.1, Ana").click();
    window.run();
    assert!(is_offered(window));
    button(window, "Remove All");
    assert!(!has(window, "\n    Junto"));
    button(window, "Remove");
    assert!(!desk.user.0.join("plugins/Meu").exists());
    assert!(program.0.join("plugins/Junto").is_dir());
    button(window, "OK");
    choose_plugin(window, "Edit", "Junto");
    tap(window, "Run Plugin");
    wait(window, "the end", |window| has(window, "Status: finished"));
    assert!(message(window).contains("vim junto"), "{}", message(window));
}

#[test]
fn a_translation_is_told_of_only_when_there_is_one() {
    let code = "def run(bk):\n\
                \tprefs = bk.getPrefs()\n\
                \tif prefs.get('again'):\n\
                \t\tfor id, href in bk.text_iter():\n\
                \t\t\tbk.writefile(id, bk.readfile(id).replace('rei', 'king'))\n\
                \tprefs['again'] = True\n\
                \tbk.savePrefs(prefs)\n\
                \treturn 0\n";
    let prepare = |user: &Folder| plugin(user, "TranslateBook", "edit", "", code);
    let Some(mut desk) = desk("tradutor", prepare) else {
        return;
    };
    let window = &mut desk.window;
    for is_translated in [false, true] {
        choose_plugin(window, "Edit", "TranslateBook");
        tap(window, "Run Plugin");
        wait(window, "the end", |window| has(window, "Status: finished"));
        tap(window, "Close");
        assert_eq!(has(window, "Book translated in memory."), is_translated);
        assert_eq!(is_modified(window), is_translated);
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for file in std::fs::read_dir(from).unwrap().flatten() {
        if file.path().is_file() {
            std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
    }
}

#[test]
#[ignore = "it needs the folder of a package in SIGIL_BUILD"]
fn the_plugins_of_this_repository_run_in_the_python_of_sigil() {
    let sigil = std::env::var("SIGIL_BUILD").unwrap();
    let page = PAGE.replace("rei e4", "[[FEN: 8/8/8/4k3/8/8/4P3/4K3 w - - 0 1]]");
    let (sample, user) = (Sample::with("deverdade", &page, PAGE), Folder::new("deverdade-user"));
    // With only chapters in it, Sigil has the images go beside them, where the
    // plugin does not look.
    let opf = OPF.replace(
        "</manifest>",
        "<item id='s' href='estilo.css' media-type='text/css'/></manifest>",
    );
    let files = [
        ("mimetype", "application/epub+zip"),
        ("livro.opf", &opf),
        ("a.xhtml", &page),
        ("b.xhtml", PAGE),
        ("estilo.css", "p{}"),
    ];
    write_epub(&sample.0, &files.map(|(path, data)| (path.to_string(), data.as_bytes()))).unwrap();
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    for name in ["InsertDiagram", "ValidateChess"] {
        copy(&own.join(name), &user.0.join("plugins").join(name));
    }
    let list = "StandardizeEpub\nInsertDiagram\nValidateChess\nSave\n";
    user.write("automateXadrez.txt", list);
    let mut window = window(Some(&sample.0));
    window.state_mut().set_user_folder(&user.0);
    window.state_mut().set_sigil(&sigil, "");
    window.run();
    tap(&mut window, "Automation");
    tap(&mut window, "Xadrez");
    wait(&mut window, "the end", |window| {
        has(window, "Abort or Ignore?") || has(window, "Automate Log")
    });
    let log = window.get_by_role_and_label(Role::MultilineTextInput, "Automate Log");
    let log = log.value().unwrap();
    assert!(log.contains("No problems found in the chess."), "{log}");
    assert!(log.contains("Automation List Completed"), "{log}");
    assert!(sample.text("OEBPS/Text/a.xhtml").contains("<img"));
    let book = Book::open(&sample.0).unwrap();
    assert!(book.paths().any(|path| path.starts_with("OEBPS/Images/") && path.ends_with(".svg")));
}
