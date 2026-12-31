//! The automation lists of Sigil: plugins, tools and saved searches that are
//! done one after the other.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use eframe::egui::{Button, Context, Ui};
use sigil_chess::json::{Get, Value};
use studio_book::plugin::Role;
use studio_book::{Book, Kind, Mending, Page};

use crate::browser::list;
use crate::chess::{Job, News, texts_of_issues};
use crate::dialogs::{Cover, Flaws, Lists, Log, Opened};
use crate::plugins::{Ended, list_of_sigil};
use crate::saved::named;
use crate::{Command, Entry, MANAGERS, Question, Studio, plain, show_entries};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// By its place in the list.
    Run(usize),
    /// By the place of its button.
    Quick(usize),
    Manage,
}

/// How many have a button.
pub const QUICK: usize = 3;

pub const LISTS_WITH_KEYS: [Entry; QUICK] = [
    plain("Run Automate List 1", Command::Automation(Act::Quick(0))),
    plain("Run Automate List 2", Command::Automation(Act::Quick(1))),
    plain("Run Automate List 3", Command::Automation(Act::Quick(2))),
];

const TRANSLATE: &str = "ChessTranslateBook";
const PARAMETER: &str = "SetPluginParameter";
const SEARCH: &str = "RunSavedSearchReplaceAll";
const AFTER_FAILURE: &str = "OnFailedRunSavedSearchReplaceAll";
const AFTER_SUCCESS: &str = "OnSuccessRunSavedSearchReplaceAll";

/// What a list may have besides the plugins, and what each does.
pub const TOOLS: [(&str, &str); 35] = [
    ("AddCover", "Add Cover to epub."),
    ("AddNavToSpine", "Add Nav to OPF Spine."),
    ("AddNavToSpineNonLinear", "Add Nav to OPF Spine with linear='no'."),
    ("CreateHTMLTOC", "Create HTML Table Of Contents."),
    ("DeleteUnusedMedia", "Delete Unused Media Resource."),
    ("DeleteUnusedStyles", "Delete Unused CSS Selectors."),
    ("GenerateNCXGuideFromNav", "Generate NCX and OPF Guide from Epub3 Nav."),
    ("GenerateTOC", "Generate TOC from Heading Tags."),
    ("MendPrettifyHTML", "Mend and Prettify all XHtml files."),
    ("MendHTML", "Mend All XHtml files."),
    (AFTER_FAILURE, "If previous search failed, run the named Saved Search."),
    (AFTER_SUCCESS, "If previous search had success, run the named Saved Search."),
    ("ReformatCSSMultipleLines", "Reformat All CSS to Multiple Lines format."),
    ("ReformatCSSSingleLines", "Reformat All CSS to Single Lines format."),
    ("RemoveNavFromSpine", "Remove Nav from OPF Spine."),
    ("RemoveNCXGuideFromEpub3", "Remove NCX and OPF Guide from Epub3."),
    ("RepoCommit", "Save a Checkpoint of the current epub."),
    (SEARCH, "Run the named Saved Search with Replace All."),
    ("Save", "Save the current epub."),
    ("SetBookBrowserToAllCSS", "Select all CSS Files in BookBrowser"),
    ("SetBookBrowserToAllHTML", "Select all HTML Files in BookBrowser"),
    ("SetBookBrowserToAllImages", "Select all Image Files in BookBrowser"),
    ("SetBookBrowserToInitialSelection", "Reset BookBrowser to its initial selection"),
    (PARAMETER, "set a string parameter to be passed to the next plugin."),
    ("SplitOnSGFSectionMarkers", "Split XHtml files on Sigil Section Markers"),
    ("StandardizeEpub", "Convert Epub layout to Sigil's historic Standard form."),
    (
        "UseStandardFileExtensions",
        "Rename files to use standard file extensions for their media type.",
    ),
    ("UpdateManifestProperties", "Update Epub3 OPF Manifest properties."),
    ("ValidateStylesheetsWithW3C", "Validate All Stylesheets with W3C in external browser."),
    ("WellFormedCheckEpub", "Perform a basic Well-Formed Check on Epub XHtml files."),
    (
        "ChessValidate",
        "Check the chess in the book: illegal moves, diagrams that do not match the line, broken \
         diagram links.",
    ),
    ("ChessRegenerateDiagrams", "Render every diagram again with the book's current settings."),
    (
        "ChessRebuildBook",
        "Rebuild the chapters, diagrams and indexes from the PGN the book carries.",
    ),
    ("ChessInsertDiagrams", "Put a diagram where each [[FEN: ...]] mark of the chapters is."),
    (
        TRANSLATE,
        "Translate the prose of the book. Say from which language into which and, if you want, by \
         which service: google, ollama, deepl or google-cloud.",
    ),
];

/// The plugins whose work the program does now, for the lists that have them.
const RETIRED: [(&str, &str); 4] = [
    ("BuildBook", "ChessRebuildBook"),
    ("InsertDiagram", "ChessInsertDiagrams"),
    ("TranslateBook", TRANSLATE),
    ("ValidateChess", "ChessValidate"),
];

/// The ones that a book of EPUB 2 has no use for.
const OF_EPUB3: [&str; 6] = [
    "GenerateNCXGuideFromNav",
    "RemoveNCXGuideFromEpub3",
    "UpdateManifestProperties",
    "RemoveNavFromSpine",
    "AddNavToSpine",
    "AddNavToSpineNonLinear",
];

/// What to write after a tool that needs more, in English.
pub fn parameter_of(tool: &str) -> Option<&'static str> {
    match tool {
        PARAMETER => Some("[String parameter for next Plugin run here]"),
        SEARCH | AFTER_FAILURE | AFTER_SUCCESS => Some("[SavedSearch full name here]"),
        TRANSLATE => Some("[Languages here, as in: en pt]"),
        _ => None,
    }
}

/// The file of a list.
pub fn file(user: &Path, name: &str) -> PathBuf {
    user.join(format!("automate{name}.txt"))
}

/// The name of a list, without what cannot be in that of a file.
pub fn list_name(text: &str) -> String {
    let is_kept = |letter: &char| !letter.is_control() && !"&/\\:*?\"<>|".contains(*letter);
    text.trim().chars().filter(is_kept).collect::<String>().replace(' ', "_")
}

/// The lists there are.
pub fn lists(user: &Path) -> Vec<String> {
    let files = std::fs::read_dir(user).into_iter().flatten().flatten();
    let name = |file: std::fs::DirEntry| {
        let name = file.file_name().into_string().ok()?;
        let name = name.strip_prefix("automate")?.strip_suffix(".txt")?;
        (!name.is_empty()).then(|| name.to_string())
    };
    let mut names: Vec<String> = files.filter_map(name).collect();
    names.sort_by_cached_key(|name| name.to_lowercase());
    names
}

/// The commands of a list, and what is said of them beside.
pub fn read(user: &Path, name: &str) -> Result<Vec<String>, String> {
    let path = file(user, name);
    let data = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let text = String::from_utf8_lossy(&data);
    let lines = text.trim_start_matches('\u{FEFF}').lines().map(str::trim);
    Ok(lines.filter(|line| !line.is_empty()).map(str::to_string).collect())
}

pub fn write(user: &Path, name: &str, lines: &[String]) -> Result<(), String> {
    let path = file(user, name);
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let done = std::fs::create_dir_all(user).and_then(|()| std::fs::write(&path, text));
    done.map_err(|error| format!("{}: {error}", path.display()))
}

/// What the program has of the lists.
pub struct Automation {
    /// The ones with a button. Until the user says which, the ones of Sigil.
    pub quick: Option<Vec<String>>,
    of_sigil: Vec<String>,
    run: Option<Run>,
}

/// A list that is being done.
struct Run {
    left: VecDeque<String>,
    present: String,
    wait: Option<Wait>,
    /// What was selected when it began.
    selected: Vec<String>,
    /// How many places the last search changed.
    replaced: Option<usize>,
    /// What the next plugin is told.
    parameter: String,
    log: Vec<String>,
}

/// What a step still waits for.
enum Wait {
    Plugin(Role),
    /// A dialog, which is accepted or not.
    Dialog,
    Translation,
    Chess(Job<Result<Value, String>>),
    /// Whether to go on over what was found.
    Answer(bool),
}

/// How a step went.
enum Step {
    Done,
    /// What there is to say of it is already in the log.
    Found(usize),
    Wait(Wait),
}

impl Automation {
    pub fn new(user: &Path) -> Automation {
        let of_sigil = list_of_sigil(user, "automate_user_map");
        Automation { quick: None, of_sigil, run: None }
    }

    pub fn quick(&self) -> Vec<String> {
        let mut names = self.quick.clone().unwrap_or_else(|| self.of_sigil.clone());
        names.resize(QUICK, String::new());
        names
    }

    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    /// Says whether to go on over what was found.
    pub fn answer(&mut self, goes_on: bool) {
        if let Some(run) = &mut self.run {
            run.wait = Some(Wait::Answer(goes_on));
        }
    }
}

impl Studio {
    pub(crate) fn automation_menu(&self, ui: &mut Ui) -> Option<Command> {
        let mut chosen = None;
        for (place, name) in lists(&self.plugins.user).iter().enumerate() {
            if ui.add_enabled(self.open.is_some(), Button::new(name)).clicked() {
                chosen = Some(Command::Automation(Act::Run(place)));
                ui.close();
            }
        }
        ui.separator();
        show_entries(ui, &self.words, &self.keys, &MANAGERS[1..], |_| true).or(chosen)
    }

    /// The buttons of the lists that have one.
    pub(crate) fn automation_buttons(&self, ui: &mut Ui) -> Option<Command> {
        let quick = self.automation.quick();
        if quick.iter().all(String::is_empty) {
            return None;
        }
        let lists = lists(&self.plugins.user);
        let mut chosen = None;
        for (number, name) in quick.iter().enumerate() {
            let Some(place) = lists.iter().position(|list| list == name) else { continue };
            let is_enabled = self.open.is_some();
            let button = Button::new(format!("A{}", number + 1)).small();
            let button = ui.add_enabled(is_enabled, button);
            if button.on_hover_text(name).clicked() {
                chosen = Some(Command::Automation(Act::Run(place)));
            }
        }
        chosen
    }

    pub(crate) fn do_automation(&mut self, act: Act) {
        match act {
            Act::Run(place) => {
                let user = self.plugins.user.clone();
                let Some(name) = lists(&user).into_iter().nth(place) else { return };
                match read(&user, &name) {
                    Ok(lines) => self.begin_list(&name, lines),
                    Err(reason) => self.question = Some(Question::Notice(reason)),
                }
            }
            Act::Quick(number) => {
                let name = self.automation.quick().swap_remove(number);
                let lists = lists(&self.plugins.user);
                if let Some(place) = lists.iter().position(|list| *list == name) {
                    self.do_automation(Act::Run(place));
                }
            }
            Act::Manage => {
                self.dialog = Some(Opened::new(Lists::new(&self.plugins.user, &self.automation)));
            }
        }
    }

    fn begin_list(&mut self, name: &str, lines: Vec<String>) {
        let Some(open) = &self.open else { return };
        let left: VecDeque<String> =
            lines.into_iter().filter(|line| !line.starts_with('#')).collect();
        if left.is_empty() {
            self.status = self.words.with("The list %1 is empty.", name);
            return;
        }
        self.automation.run = Some(Run {
            left,
            present: String::new(),
            wait: None,
            selected: open.selection(),
            replaced: None,
            parameter: String::new(),
            log: Vec::new(),
        });
    }

    /// Does the next step of the list that is being done, if nothing is in the
    /// way of it.
    pub(crate) fn automate(&mut self, ctx: &Context) {
        if self.dialog.is_some() || self.question.is_some() {
            return;
        }
        let Some(mut run) = self.automation.run.take() else { return };
        let done = match run.wait.take() {
            Some(wait) => self.waited(wait),
            None => match run.left.pop_front() {
                Some(command) => {
                    self.status.clear();
                    run.log.push(format!("{command} {}", self.words.get("running")));
                    run.present = command;
                    self.step(ctx, &mut run)
                }
                None => return self.end_list(run, "Automation List Completed"),
            },
        };
        // What another part of the program would have told the user.
        let done = match self.question.take() {
            Some(Question::Notice(reason)) => Err(reason),
            other => {
                self.question = other;
                done
            }
        };
        // One frame for each, for the user to see how it goes.
        ctx.request_repaint();
        match done {
            Ok(Step::Wait(wait)) => run.wait = Some(wait),
            Ok(Step::Done) => run.log.extend(self.said()),
            Ok(Step::Found(count)) => {
                let said = self.said().unwrap_or_default().trim_end().to_string();
                let found: Vec<&str> = said.lines().collect();
                let words = &self.words;
                run.log.push(said.clone());
                run.log.push(format!(
                    "{}: {} {} {count}",
                    words.get("Validation tool"),
                    run.present,
                    words.get("found errors")
                ));
                let text = words.get("Validation tool found errors - Abort or Ignore?");
                self.question = Some(Question::Flawed(format!("{text}{}", list(&found))));
            }
            Err(reason) => {
                run.log.extend(Some(reason).filter(|reason| !reason.is_empty()));
                run.log.push(format!("{} {}", run.present, self.words.get("failed")));
                return self.end_list(run, "Automation List Failed");
            }
        }
        self.automation.run = Some(run);
    }

    /// What a step has to say, which goes to the log. It may be too long for the
    /// status line.
    fn said(&mut self) -> Option<String> {
        Some(std::mem::take(&mut self.status)).filter(|said| !said.is_empty())
    }

    fn end_list(&mut self, mut run: Run, how: &'static str) {
        self.say(how);
        run.log.push(self.status.clone());
        self.dialog = Some(Opened::new(Log::new("Automate Log", run.log.join("\n"))));
    }

    /// How a step ended that took its time.
    fn waited(&mut self, wait: Wait) -> Result<Step, String> {
        match wait {
            Wait::Plugin(role) => match self.plugins.ended.take() {
                Some(Ended { is_success: true, findings: 0 }) => {
                    if role == Role::Validation && self.status.is_empty() {
                        self.say("Validation Tool Reported No Problems Found");
                    }
                    Ok(Step::Done)
                }
                Some(Ended { is_success: true, findings }) => Ok(Step::Found(findings)),
                Some(_) => Err(self.status.clone()),
                None => Err(self.words.get("Plugin cancelled").into()),
            },
            Wait::Dialog if self.was_accepted => Ok(Step::Done),
            Wait::Dialog => Err(String::new()),
            Wait::Translation => match self.chess.translated.take() {
                Some(ended) => ended.map(|()| Step::Done),
                None => Err(self.words.get("The translation was cancelled.").into()),
            },
            Wait::Answer(true) => {
                self.say("Ignored Validation Errors");
                Ok(Step::Done)
            }
            Wait::Answer(false) => {
                Err(self.words.get("Aborted due to Validation Errors").to_string())
            }
            Wait::Chess(job) => match job.news() {
                News::Waiting => Ok(Step::Wait(Wait::Chess(job))),
                News::Done => Err(String::new()),
                News::Some(reply) => {
                    let reply = reply?;
                    self.status = texts_of_issues(&self.words, &reply);
                    if reply.integer("error_count", 0) > 0 {
                        return Err(std::mem::take(&mut self.status));
                    }
                    Ok(Step::Done)
                }
            },
        }
    }

    fn step(&mut self, ctx: &Context, run: &mut Run) -> Result<Step, String> {
        let command = run.present.clone();
        if let Some(place) = self.plugins.place(&command) {
            let plugin = self.plugins.found()[place].clone();
            let parameter = std::mem::take(&mut run.parameter);
            self.run_plugin(ctx, &plugin, Some(&parameter))?;
            return Ok(Step::Wait(Wait::Plugin(plugin.role)));
        }
        let (tool, parameter) = command.split_once(' ').unwrap_or((&command, ""));
        let parameter = parameter.trim();
        let retired = RETIRED.iter().find(|(plugin, _)| *plugin == tool);
        let tool = retired.map_or(tool, |(_, tool)| tool);
        let is_epub3 = self.book().is_some_and(|book| book.package().is_epub3());
        if OF_EPUB3.contains(&tool) && !is_epub3 {
            self.say("skipped since not an epub3");
            return Ok(Step::Done);
        }
        let Some(open) = &mut self.open else { return Err(String::new()) };
        match tool {
            PARAMETER => run.parameter = parameter.to_string(),
            SEARCH | AFTER_FAILURE | AFTER_SUCCESS => {
                let is_due = match tool {
                    AFTER_FAILURE => run.replaced == Some(0),
                    AFTER_SUCCESS => run.replaced.is_some_and(|count| count > 0),
                    _ => true,
                };
                if is_due {
                    run.replaced = Some(self.run_saved(ctx, parameter)?);
                } else {
                    self.say("Conditional search did not run.");
                }
            }
            "Save" => {
                if !self.save_book(ctx, None) {
                    return Err(String::new());
                }
            }
            "WellFormedCheckEpub" => {
                let flaws = Flaws::new(&open.book, &self.words);
                if flaws.count() > 0 {
                    self.status = flaws.text();
                    return Ok(Step::Found(flaws.count()));
                }
                self.say("Validation Tool Reported No Problems Found");
            }
            "MendPrettifyHTML" => self.mend(ctx, Mending::Prettify),
            "MendHTML" => self.mend(ctx, Mending::Mend),
            "ValidateStylesheetsWithW3C" => self.validate_styles(ctx)?,
            "RepoCommit" => self.create_checkpoint(ctx)?,
            "DeleteUnusedMedia" => {
                let unused = self.unused_media()?;
                if unused.is_empty() {
                    self.say("There are no unused image, video or audio files.");
                } else {
                    self.alter(ctx, &BTreeMap::new(), |book| book.remove(&unused))?;
                    self.status = self.words.with("Files deleted: %1", &unused.len().to_string());
                }
            }
            "DeleteUnusedStyles" => {
                let unused = self.unused_selectors()?;
                if unused.is_empty() {
                    self.say("There are no unused stylesheet selectors.");
                } else {
                    let unused: Vec<(String, usize)> =
                        unused.into_iter().map(|it| (it.path, it.at)).collect();
                    self.drop_selectors(ctx, &unused);
                }
            }
            "StandardizeEpub" => self.restructure(ctx)?,
            // The other is how the C++ looks for it, letters changed.
            "UseStandardFileExtensions" | "UseStanadrdFileExtensions" => {
                self.use_standard_names(ctx)?;
            }
            "SplitOnSGFSectionMarkers" => {
                let new = self.alter(ctx, &BTreeMap::new(), Book::split_at_markers)?;
                self.status = self.words.with("Files added: %1", &new.len().to_string());
            }
            "AddCover" => {
                self.dialog = Some(Opened::new(Cover::new(&open.book)));
                return Ok(Step::Wait(Wait::Dialog));
            }
            "GenerateTOC" => {
                let title = self.words.written("Table of Contents").to_string();
                let headings = open.book.headings();
                self.alter(ctx, &BTreeMap::new(), |book| book.set_headings(&headings, &title))?;
                self.say("Table Of Contents generated.");
            }
            "CreateHTMLTOC" => self.make_page(ctx, Page::Contents)?,
            "ReformatCSSMultipleLines" => self.reformat_styles(ctx, false)?,
            "ReformatCSSSingleLines" => self.reformat_styles(ctx, true)?,
            "GenerateNCXGuideFromNav" => self.make_ncx(ctx)?,
            "RemoveNCXGuideFromEpub3" => self.drop_ncx(ctx)?,
            "UpdateManifestProperties" => self.update_properties(ctx)?,
            "RemoveNavFromSpine" => self.read_nav(ctx, None)?,
            "AddNavToSpine" => self.read_nav(ctx, Some(true))?,
            "AddNavToSpineNonLinear" => self.read_nav(ctx, Some(false))?,
            "ChessValidate" => {
                let job = self.check_chess(ctx).ok_or_else(String::new)?;
                return Ok(Step::Wait(Wait::Chess(job)));
            }
            "ChessRegenerateDiagrams" | "ChessRebuildBook" => {
                if self.rebuild_book(ctx, false) {
                    return Ok(Step::Wait(Wait::Dialog));
                }
            }
            "ChessInsertDiagrams" => {
                let unreadable = self.fill_marks(ctx)?;
                if !unreadable.is_empty() {
                    self.status += &format!("\n{}", self.said_of_marks(&unreadable));
                }
            }
            TRANSLATE => {
                if self.translate_alone(ctx, parameter)? {
                    return Ok(Step::Wait(Wait::Translation));
                }
            }
            "SetBookBrowserToAllCSS" => select(open, |kind| kind == Kind::Style),
            "SetBookBrowserToAllHTML" => select(open, |kind| kind == Kind::Chapter),
            "SetBookBrowserToAllImages" => {
                select(open, |kind| matches!(kind, Kind::Image | Kind::Drawing));
            }
            "SetBookBrowserToInitialSelection" => {
                let selected = run.selected.iter().filter(|path| open.book.contains(path));
                let selected = selected.cloned().collect();
                open.reveal(selected);
            }
            _ => return Err(self.words.get("Missing or unknown plugin or tool").to_string()),
        }
        Ok(Step::Done)
    }

    /// Replaces everything that the search of the user with this name finds, or
    /// the ones of the group with this name.
    fn run_saved(&mut self, ctx: &Context, name: &str) -> Result<usize, String> {
        let rows = self.saved.searches.rows()?;
        let is_wanted = |own: &str| {
            own == name || name.ends_with('/') && own.starts_with(name) && !own.ends_with('/')
        };
        let texts: Vec<[String; 3]> = named(rows)
            .into_iter()
            .filter(|(own, item)| !item.is_group && is_wanted(own))
            .map(|(_, item)| item.texts.clone())
            .collect();
        if name.is_empty() || texts.is_empty() {
            return Err(self.words.get("Missing or unknown Saved Search name").to_string());
        }
        let mut count = 0;
        for [find, replacement, options] in texts {
            let mut search = self.find.search();
            (search.query.text, search.replacement) = (find, replacement);
            search.read_options(&options);
            count += self.replace_every(ctx, &search)?;
        }
        self.status = self.words.with("Replacements made: %1", &count.to_string());
        Ok(count)
    }
}

fn select(open: &mut crate::open::Open, is_wanted: impl Fn(Kind) -> bool) {
    let listing = open.book.listing().into_iter().filter(|(kind, _)| is_wanted(*kind));
    let files = listing.flat_map(|(_, files)| files).map(str::to_string).collect();
    open.reveal(files);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_the_files_of_sigil() {
        let folder = std::env::temp_dir().join(format!("studio-automate-{}", std::process::id()));
        assert_eq!(lists(&folder), [""; 0]);
        let lines = ["# primeiro", "Save", "SetPluginParameter  a b"].map(str::to_string);
        write(&folder, "b", &lines).unwrap();
        std::fs::write(file(&folder, "A"), "\u{FEFF}  Save \r\n\r\nMendHTML").unwrap();
        std::fs::write(folder.join("automate.txt"), "").unwrap();
        assert_eq!(lists(&folder), ["A", "b"]);
        assert_eq!(read(&folder, "b").unwrap(), lines);
        assert_eq!(read(&folder, "A").unwrap(), ["Save", "MendHTML"]);
        assert!(read(&folder, "c").is_err());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(list_name(" Meu/ livro & \\eu\n"), "Meu_livro__eu");
    }

    #[test]
    fn no_tool_is_there_twice() {
        let mut names = TOOLS.map(|(name, _)| name).to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), TOOLS.len());
        assert!(OF_EPUB3.iter().all(|name| names.contains(name)));
        assert!(RETIRED.iter().all(|(_, tool)| names.contains(tool)));
    }
}
