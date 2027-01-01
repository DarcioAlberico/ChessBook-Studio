//! The page of a chapter in the web view of the system, which needs a real window.
//! It opens one, so it only runs when it is asked to:
//!
//!     STUDIO_REAL_WINDOW=1 cargo test --test page
//!
//! On Linux `xdotool` works the mouse and the keyboard, and a window manager has to
//! be there to give the window the keyboard.

use std::collections::VecDeque;
use std::process::exit;
use std::time::{Duration, Instant};

use chessbook_studio::pages::{Link, policy};
use chessbook_studio::preview::{Dress, Event, Preview};
use eframe::egui::{self, CentralPanel, Context, FullOutput, Panel, Ui};
use sigil_chess::json::json;
use studio_book::Book;

const OPF: &str = "<package version='3.0'><manifest>\
    <item id='a' href='a%20b.xhtml' media-type='application/xhtml+xml'/>\
    <item id='c' href='c.xhtml' media-type='application/xhtml+xml'/>\
    <item id='s' href='s.css' media-type='text/css'/>\
    <item id='j' href='j.js' media-type='text/javascript'/>\
    <item id='p' href='p.svg' media-type='image/svg+xml'/></manifest>\
    <spine><itemref idref='a'/></spine></package>";

const CHAPTER: &str = "<html xmlns='http://www.w3.org/1999/xhtml'><head><title>t</title>\
    <link rel='stylesheet' href='s.css'/><script src='j.js'></script></head><body>\
    <p>Lance: <b id='b'>1. e4</b></p><img src='p.svg' alt=''/>\
    <a href='c.xhtml#m'>c</a><div style='height:3000px'></div><p id='fim'>fim</p></body></html>";

const PICTURE: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='30'/>";

/// How long a step may take. The first page of a machine is slow to come.
const PATIENCE: Duration = Duration::from_secs(60);

/// What the page says of itself, in the address of a link that leads nowhere.
const SAID: &str = "https://said.invalid/";

fn book() -> Book {
    let path = std::env::temp_dir().join(format!("studio-page-{}.epub", std::process::id()));
    let files = [
        ("mimetype", "application/epub+zip"),
        ("livro.opf", OPF),
        ("a b.xhtml", CHAPTER),
        (
            "c.xhtml",
            "<html xmlns='http://www.w3.org/1999/xhtml'><body><p id='m'>c</p></body></html>",
        ),
        ("s.css", "b{letter-spacing:7px}"),
        ("j.js", "window.ran = true"),
        ("p.svg", PICTURE),
    ];
    let files = files.map(|(path, data)| (path.to_string(), data.as_bytes()));
    sigil_chess_io::archive::write_epub(&path, &files).unwrap();
    let book = Book::open(&path).unwrap();
    let _ = std::fs::remove_file(path);
    book
}

type Act = Box<dyn FnOnce(&mut Walk, &Context, &eframe::Frame)>;
type Test = Box<dyn Fn(&Walk) -> bool>;

/// Something to do, and how it is known to be done.
struct Step(&'static str, Act, Test);

struct Walk {
    preview: Preview,
    steps: VecDeque<Step>,
    /// What waits for its end, since when.
    present: Option<(&'static str, Test, Instant)>,
    /// What came of the page and what was typed in the window, since the step began.
    events: Vec<Event>,
    typed: String,
    is_hidden: bool,
    /// Where the page is in the window, in points, and how many pixels one has.
    place: egui::Rect,
    scale: f32,
}

fn step(
    name: &'static str,
    act: impl FnOnce(&mut Walk, &Context, &eframe::Frame) + 'static,
    test: impl Fn(&Walk) -> bool + 'static,
) -> Step {
    Step(name, Box::new(act), Box::new(test))
}

/// Has the page say what `script` is worth, and tests it.
fn say(
    name: &'static str,
    script: &'static str,
    test: impl Fn(&Walk, &str) -> bool + 'static,
) -> Step {
    let ask = move |walk: &mut Walk, _: &Context, _: &eframe::Frame| {
        walk.preview.run(&format!("location.href = '{SAID}' + encodeURIComponent({script})"));
    };
    step(name, ask, move |walk| walk.said().is_some_and(|said| test(walk, &said)))
}

fn load(name: &'static str, path: &'static str, mark: &'static str, revision: u64) -> Step {
    let ask = move |walk: &mut Walk, ctx: &Context, frame: &eframe::Frame| {
        walk.preview.load(ctx, frame.embedded_views(), path, mark, revision).unwrap();
    };
    step(name, ask, |walk| walk.preview.is_ready())
}

fn dress(runs_scripts: bool) -> Dress {
    Dress {
        style: ":where(html){font-size:23px}".into(),
        keys: vec!["Ctrl+s".into(), "F3".into()],
        policy: policy(false, runs_scripts),
        is_dark: false,
        sheet: "html{letter-spacing:3px}".into(),
    }
}

impl Walk {
    fn said(&self) -> Option<String> {
        self.events.iter().find_map(|event| match event {
            Event::Follow(Link::Outside(address)) => {
                Some(studio_book::path::decode(address.strip_prefix(SAID)?))
            }
            _ => None,
        })
    }

    fn go_on(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if let Some((name, test, since)) = &self.present {
            if test(self) {
                println!("ok: {name} ({:.1} s)", since.elapsed().as_secs_f32());
                self.present = None;
            } else if since.elapsed() > PATIENCE {
                println!("FAILED: {name}\n{:?}\ntyped: {:?}", self.events, self.typed);
                exit(1);
            }
        }
        if self.present.is_none() {
            let Some(Step(name, act, test)) = self.steps.pop_front() else {
                return ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            };
            self.events.clear();
            self.typed.clear();
            act(self, ctx, frame);
            self.present = Some((name, test, Instant::now()));
        }
    }
}

impl eframe::App for Walk {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        Panel::left("left").exact_size(200.0).show(ui, |ui| ui.label("janela"));
        CentralPanel::default().show(ui, |ui| {
            (self.place, self.scale) = (ui.available_rect_before_wrap(), ctx.pixels_per_point());
            if !self.is_hidden {
                self.preview.place(ui);
            }
        });
        for event in ctx.input(|input| input.raw.events.clone()) {
            if let egui::Event::Text(text) = event {
                self.typed += &text;
            }
        }
        self.events.extend(self.preview.events());
        self.go_on(&ctx, frame);
        ctx.request_repaint_after(Duration::from_millis(20));
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        self.preview.arrange(ctx, output);
    }
}

/// What the mouse and the keyboard do in it, worked from outside.
#[cfg(target_os = "linux")]
fn worked() -> Vec<Step> {
    fn tool(commands: String) {
        std::thread::spawn(move || {
            // For the window to be done with what went before.
            std::thread::sleep(Duration::from_millis(700));
            let words: Vec<&str> = commands.split(' ').collect();
            let done = std::process::Command::new("xdotool").args(&words).status();
            assert!(done.is_ok_and(|status| status.success()), "xdotool {commands}");
        });
    }
    /// To a place of the page, from its corner.
    fn over(walk: &Walk, ctx: &Context, x: f32, y: f32) -> String {
        let window = ctx.input(|input| input.viewport().inner_rect).unwrap().min.to_vec2();
        let place = (walk.place.min + window + egui::vec2(x, y)) * ctx.pixels_per_point();
        format!("mousemove {} {}", place.x.round(), place.y.round())
    }
    let point = |x, y, then: &'static str| {
        move |walk: &mut Walk, ctx: &Context, _: &eframe::Frame| {
            tool(format!("{} {then}", over(walk, ctx, x, y)));
        }
    };
    let keys = |what: &'static str| {
        move |_: &mut Walk, _: &Context, _: &eframe::Frame| tool(what.to_string())
    };
    let is_spot = |walk: &Walk| walk.events.iter().any(|it| matches!(it, Event::Spot { .. }));
    let has = |keys: &'static str| {
        move |walk: &Walk| walk.events.contains(&Event::Keys(keys.to_string()))
    };
    vec![
        step("typing goes to the window under the page", point(60.0, 200.0, "type abc"), |walk| {
            walk.typed == "abc"
        }),
        step("a click tells the place", point(60.0, 35.0, "click 1"), is_spot),
        step("a click gives the page the keyboard", keys("key ctrl+s"), has("Ctrl+s")),
        step("and it is not of the window", keys("key F3"), move |walk| {
            has("F3")(walk) && walk.typed.is_empty()
        }),
        step("the window takes it back", |walk, _, _| walk.preview.leave(), |_| true),
        step("and types under the pointer", keys("type def"), |walk| walk.typed == "def"),
        step("the page is given it", |walk, _, _| walk.preview.enter(), |_| true),
        step("and has it", keys("key F3"), has("F3")),
        step("a click in the window", point(-100.0, 100.0, "click 1 type ghi"), |walk| {
            walk.typed == "ghi"
        }),
        step("the wheel turns the page", point(60.0, 200.0, "click 5 click 5"), |walk| {
            walk.present.as_ref().is_some_and(|(_, _, since)| since.elapsed().as_secs() > 2)
        }),
        say("which goes down", "scrollY", |walk, said| {
            walk.events.len() == 1 && said.parse::<f32>().is_ok_and(|down| down > 10.0)
        }),
    ]
}

#[cfg(not(target_os = "linux"))]
fn worked() -> Vec<Step> {
    Vec::new()
}

fn steps() -> VecDeque<Step> {
    let mut steps = vec![
        step("a dress", |walk, _, _| walk.preview.wear(dress(false), (0, false)), |_| true),
        load("a chapter", "a b.xhtml", "", 1),
        say(
            "it has the files of the book, and the scripts do not run",
            "[getComputedStyle(document.querySelector('b')).letterSpacing, document.images[0].naturalWidth, \
             getComputedStyle(document.documentElement).fontSize,
             getComputedStyle(document.documentElement).letterSpacing, typeof ran].join()",
            |_, said| said == "7px,40,23px,3px,undefined",
        ),
        say("it is as wide as its place", "innerWidth * devicePixelRatio", |walk, said| {
            let (wide, place) = (said.parse::<f32>().unwrap(), walk.place.width() * walk.scale);
            (wide - place).abs() < 3.0
        }),
    ];
    steps.extend(worked());
    steps.extend([
        step(
            "a link is followed by the window",
            |walk, _, _| walk.preview.run("document.links[0].click()"),
            |walk| {
                let link = Link::File("c.xhtml".into(), "m".into());
                walk.events.contains(&Event::Follow(link))
            },
        ),
        load("the same again", "a b.xhtml", "", 2),
        load("another", "c.xhtml", "", 2),
        load("a mark of the first", "a b.xhtml", "fim", 2),
        say("which is in sight", "scrollY > 1000", |_, said| said == "true"),
        step("hidden", |walk, _, _| walk.is_hidden = true, |_| true),
        step("and back", |walk, _, _| walk.is_hidden = false, |_| true),
        load("the other again", "c.xhtml", "", 2),
        step("twice as large", |walk, _, _| walk.preview.zoom(2.0), |_| true),
        say("it is", "document.body.textContent + (innerWidth < 500)", |_, said| said == "ctrue"),
        step("another dress", |walk, _, _| walk.preview.wear(dress(true), (1, false)), |_| true),
        load("its chapter", "a b.xhtml", "", 4),
        say("where the scripts run", "String(window.ran)", |_, said| said == "true"),
        step(
            "a whole book is lent",
            |walk, _, _| {
                let page = "<!DOCTYPE html><html><head><title>t</title>\
                            <style>@page{size:148mm 210mm}</style></head><body>\
                            <h1>Primeiro</h1><img src=\"Images/d.svg\"/>\
                            <h1 style=\"break-before:page\">Segundo</h1><p>\
                            <span role=\"heading\" aria-level=\"2\" style=\"position:absolute;\
                            font-size:1px;color:transparent\">Terceiro</span>x</p></body></html>";
                let drawing =
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"30\" height=\"9\"/>";
                walk.preview.pages.lend("whole/", "text/html", page.into());
                walk.preview.pages.lend("whole/Images/d.svg", "image/svg+xml", drawing.into());
            },
            |_| true,
        ),
        load("to be printed", "whole/", "", 4),
        say("with the images beside it", "document.images[0].naturalWidth", |_, said| said == "30"),
    ]);
    if cfg!(windows) {
        let options = json!({
            "preferCSSPageSize": true,
            "generateTaggedPDF": true,
            "generateDocumentOutline": true,
            "transferMode": "ReturnAsStream",
        });
        steps.push(step(
            "or written as a PDF of two pages, with its headings",
            move |walk, ctx, _| assert!(walk.preview.write_pdf(ctx, &options)),
            |walk| {
                let written = walk.events.iter().find_map(|event| match event {
                    Event::Pdf(written) => Some(written),
                    _ => None,
                });
                let Some(written) = written else { return false };
                let data = written.as_ref().unwrap();
                let text = String::from_utf8_lossy(data);
                assert!(text.starts_with("%PDF-") && text.contains("/Count 2"), "{text}");
                assert!(text.contains("/Outlines"), "{text}");
                // What only the table of contents names is a bookmark too.
                assert!(text.contains("/Title (Terceiro)"), "{text}");
                true
            },
        ));
    }
    steps.into()
}

fn main() {
    if std::env::var_os("STUDIO_REAL_WINDOW").is_none() {
        println!("STUDIO_REAL_WINDOW is not set: nothing is tested");
        return;
    }
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    chessbook_studio::for_the_page(&mut options);
    let make = |_: &eframe::CreationContext| {
        let preview = Preview::default();
        preview.pages.update(&book());
        Ok(Box::new(Walk {
            preview,
            steps: steps(),
            present: None,
            events: Vec::new(),
            typed: String::new(),
            is_hidden: false,
            place: egui::Rect::ZERO,
            scale: 1.0,
        }) as Box<dyn eframe::App>)
    };
    eframe::run_native("studio-page", options, Box::new(make)).unwrap();
    println!("ok: all");
}
