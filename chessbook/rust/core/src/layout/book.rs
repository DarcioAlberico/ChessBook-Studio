//! Building a whole book: chapters, a template, generated indexes, and the
//! source PGN kept inside.
//!
//! That last part is the difference between a converter and an editor. A year
//! later the application can reopen the book, change the diagram size and
//! rebuild it, without the author having to find the original files.

use super::basic::{
    DiagramMode, FontChoice, diagram_font, figure_parts, figurine_assets, side_to_move,
};
use super::cache::{BuildCache, CacheEntry, GameFacts, game_digest};
use super::epub::{BookFile, EpubBuilder, Files};
use super::indexes::{self, Aliases};
use super::templates::{ChapterRule, Template, load_template};
use super::typeset::{Renderer, TypesetOptions, typeset_game};
use super::{document, language_attributes};
use crate::core::eco::classify_game;
use crate::core::game::{DiagramRequest, Game, Texts};
use crate::core::pgn::game_to_pgn;
use crate::error::{Error, Result};
use crate::hash::sha256_hex;
use crate::json::{self, Get, Map, Number, Value, json, text_of};
use crate::pystr;
use crate::render::fontdiag::FontDiagramOptions;
use crate::render::svg::RenderOptions;
use crate::render::xmltext::xml_escape;
use crate::translate::protect::{protect_game, snapshot_svg};

const PROJECT_SCHEMA: i64 = 1;

/// Raised when the typesetter's output changes for options that would otherwise
/// give the same fingerprint. 2: a set-up position can have a diagram. 3: the
/// SVG no longer draws a side-to-move mark of its own. 4: comments are set in
/// the book's notation.
pub const CACHE_INPUTS_VERSION: i64 = 4;

/// When to work out a game's ECO code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClassifyEco {
    Missing,
    Always,
    Never,
}

/// Everything that decides what a book looks like and contains.
#[derive(Clone, Debug, PartialEq)]
pub struct BookSpec {
    pub title: String,
    pub author: String,
    pub language: String,
    pub template: String,
    pub notation_language: String,
    pub figurine: bool,
    /// Set figurines in the chess font instead of the Unicode symbols.
    pub figurine_font: bool,
    pub castling: String,
    pub diagram_mode: String,
    /// 0 for whatever the template says. Kept as it was given, whole or not,
    /// because it is written into the project and into cache keys.
    pub diagram_size_mm: Number,
    pub diagram_orientation: String,
    pub diagram_coordinates: bool,
    pub auto_diagram_every: i64,
    pub font_profile: String,
    pub font_border: String,
    pub embed_font: bool,
    pub chapters: ChapterRule,
    pub indexes: Vec<String>,
    pub player_aliases: Map<String, Value>,
    /// `missing` fills in a code by replaying the game, `always` overrides the
    /// PGN's own as well, `never` does neither.
    pub classify_eco: String,
    /// Keep the PGN and the project in the book, to rebuild it from itself.
    pub keep_source: bool,
    /// Prepare the book for an online translator: headers are protected and
    /// diagrams left out until the translation is finished.
    pub translation_mode: bool,
    /// What the author recorded about fonts. Only the validator reads it.
    pub fonts: Value,
}

impl Default for BookSpec {
    fn default() -> Self {
        BookSpec {
            title: "Chess Games".into(),
            author: String::new(),
            language: "en".into(),
            template: "nic-classic".into(),
            notation_language: "en".into(),
            figurine: true,
            figurine_font: false,
            castling: "O-O".into(),
            diagram_mode: "svg".into(),
            diagram_size_mm: json::float_number(0.0),
            diagram_orientation: "white".into(),
            diagram_coordinates: false,
            auto_diagram_every: 0,
            font_profile: "chessmerida".into(),
            font_border: "thin".into(),
            embed_font: true,
            chapters: ChapterRule::default(),
            indexes: ["players", "openings", "games"].map(String::from).to_vec(),
            player_aliases: Map::new(),
            classify_eco: "missing".into(),
            keep_source: true,
            translation_mode: false,
            fonts: json!({}),
        }
    }
}

/// Refuses a setting of `data` that `known` does not have.
fn refuse_unknown(class: &str, data: &Value, known: &Value) -> Result<()> {
    let mut names = data.as_object().into_iter().flat_map(Map::keys);
    match names.find(|name| known.get(name).is_none()) {
        None => Ok(()),
        Some(name) => {
            let name = pystr::repr(name);
            let message = format!("{class}.__init__() got an unexpected keyword argument {name}");
            Err(Error::new("TypeError", message))
        }
    }
}

impl BookSpec {
    /// Reads a project. A setting this version does not know is refused: a book
    /// built without it would silently not be the one that was asked for.
    pub fn from_project(data: &Value) -> Result<BookSpec> {
        let house = BookSpec::default();
        refuse_unknown("BookSpec", data, &house.to_project())?;
        refuse_unknown("ChapterRule", data.field("chapters"), &house.chapters.to_value())?;
        Ok(BookSpec {
            title: data.text_or("title", &house.title),
            author: data.text("author"),
            language: data.text_or("language", &house.language),
            template: data.text_or("template", &house.template),
            notation_language: data.text_or("notation_language", &house.notation_language),
            figurine: data.flag_or("figurine", true),
            figurine_font: data.flag("figurine_font"),
            castling: data.text_or("castling", &house.castling),
            diagram_mode: data.text_or("diagram_mode", &house.diagram_mode),
            diagram_size_mm: match data.field("diagram_size_mm") {
                Value::Number(size) => size.clone(),
                _ => json::float_number(data.number("diagram_size_mm", 0.0)),
            },
            diagram_orientation: data.text_or("diagram_orientation", &house.diagram_orientation),
            diagram_coordinates: data.flag("diagram_coordinates"),
            auto_diagram_every: data.integer("auto_diagram_every", 0),
            font_profile: data.text_or("font_profile", &house.font_profile),
            font_border: data.text_or("font_border", &house.font_border),
            embed_font: data.flag_or("embed_font", true),
            chapters: ChapterRule::from_value(data.field("chapters")),
            indexes: match data.field("indexes") {
                Value::Null => house.indexes,
                _ => data.texts("indexes"),
            },
            player_aliases: data.entries("player_aliases"),
            classify_eco: data.text_or("classify_eco", &house.classify_eco),
            keep_source: data.flag_or("keep_source", true),
            translation_mode: data.flag("translation_mode"),
            fonts: match data.field("fonts") {
                Value::Null => house.fonts,
                fonts => fonts.clone(),
            },
        })
    }

    pub fn to_project(&self) -> Value {
        json!({
            "schema": PROJECT_SCHEMA,
            "title": self.title,
            "author": self.author,
            "language": self.language,
            "template": self.template,
            "notation_language": self.notation_language,
            "figurine": self.figurine,
            "figurine_font": self.figurine_font,
            "castling": self.castling,
            "diagram_mode": self.diagram_mode,
            "diagram_size_mm": self.diagram_size_mm,
            "diagram_orientation": self.diagram_orientation,
            "diagram_coordinates": self.diagram_coordinates,
            "auto_diagram_every": self.auto_diagram_every,
            "font_profile": self.font_profile,
            "font_border": self.font_border,
            "embed_font": self.embed_font,
            "chapters": self.chapters.to_value(),
            "indexes": self.indexes,
            "player_aliases": self.player_aliases,
            "classify_eco": self.classify_eco,
            "keep_source": self.keep_source,
            "translation_mode": self.translation_mode,
            "fonts": self.fonts,
        })
    }

    fn eco_mode(&self) -> Result<ClassifyEco> {
        match self.classify_eco.as_str() {
            "missing" => Ok(ClassifyEco::Missing),
            "always" => Ok(ClassifyEco::Always),
            "never" => Ok(ClassifyEco::Never),
            mode => {
                let mode = pystr::repr(mode);
                let known = "expected missing, always or never";
                Err(Error::value(format!("unknown ECO mode {mode}; {known}")))
            }
        }
    }

    fn aliases(&self) -> Aliases {
        let spellings = |names: &Value| {
            names.as_array().into_iter().flatten().map(text_of).collect::<Vec<String>>()
        };
        self.player_aliases.iter().map(|(name, all)| (name.clone(), spellings(all))).collect()
    }
}

/// A finished book, and a record of what went into it.
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltBook {
    pub files: Files,
    pub game_count: usize,
    pub chapter_count: usize,
    pub diagram_count: usize,
    pub unique_diagrams: usize,
    pub index_count: usize,
    pub embedded_fonts: Vec<String>,
    pub warnings: Vec<String>,
    /// How many games were reused and how many typeset; empty without a cache.
    pub cache_stats: Value,
}

/// What is settled for the whole book before any game is set.
struct Plan<'a> {
    spec: &'a BookSpec,
    mode: DiagramMode,
    eco: ClassifyEco,
    typeset: TypesetOptions,
    svg: RenderOptions,
    font: FontDiagramOptions,
    fingerprint: String,
}

/// Builds a complete book.
///
/// With a cache, games that did not change since the last build are not set
/// again. The result is the same either way, to the byte.
///
/// The games are left with the ECO code and opening they were printed with.
pub fn build(
    games: &mut [Game],
    spec: &BookSpec,
    mut cache: Option<&mut BuildCache>,
) -> Result<BuiltBook> {
    let mut protected: Vec<Game>;
    let book = if spec.translation_mode {
        protected = games.iter().map(protect_game).collect();
        &mut protected
    } else {
        games
    };

    let mode = DiagramMode::from_name(&spec.diagram_mode)?;
    let template = load_template(&spec.template)?;
    let given_size = spec.diagram_size_mm.as_f64().unwrap_or(0.0);
    let size = if given_size == 0.0 {
        json::float_number(template.diagram_size_mm)
    } else {
        spec.diagram_size_mm.clone()
    };
    let size_mm = size.as_f64().unwrap_or(0.0);
    let font_choice = FontChoice {
        profile: spec.font_profile.clone(),
        border: spec.font_border.clone(),
        square_em: 1.0,
        board_mm: size_mm,
        embed: spec.embed_font,
    };
    let mut builder = EpubBuilder::new(&spec.title, &spec.author, &spec.language);

    // The family has to be known while the moves are being marked up, and only
    // trying tells whether it can be embedded at all.
    let mut figurines = Default::default();
    if !spec.translation_mode && spec.figurine && spec.figurine_font {
        figurines = figurine_assets(&font_choice, &spec.notation_language, &mut builder)?;
    }
    let family = figurines.embedded.clone().unwrap_or_default();
    let plan = Plan {
        spec,
        mode,
        eco: spec.eco_mode().or_else(|error| {
            // Only a game would have asked.
            if book.is_empty() { Ok(ClassifyEco::Never) } else { Err(error) }
        })?,
        fingerprint: fingerprint(spec, template, &size, &family),
        typeset: TypesetOptions {
            notation_language: spec.notation_language.clone(),
            figurine: spec.figurine,
            figurine_font_family: family.clone(),
            castling: spec.castling.clone(),
            max_variation_depth: template.max_variation_depth,
            diagram_start_position: template.diagram_start_position,
            run_in_prose: template.run_in_prose,
            ..TypesetOptions::default()
        },
        svg: RenderOptions {
            size_mm: size,
            orientation: spec.diagram_orientation.clone(),
            coordinates: spec.diagram_coordinates,
            // The caption carries the mark, in every diagram mode. Left on, the
            // SVG would draw a second one.
            side_to_move: "none".into(),
            ..RenderOptions::default()
        },
        font: FontDiagramOptions {
            profile: spec.font_profile.clone(),
            orientation: spec.diagram_orientation.clone(),
            border: spec.font_border.clone(),
            ..FontDiagramOptions::default()
        },
    };
    if let Some(cache) = cache.as_deref_mut() {
        cache.begin();
    }

    let chapters = spec.chapters.group(book)?;
    let mut diagrams = Texts::new();
    let mut diagram_count = 0;
    let mut order = Vec::with_capacity(book.len());
    let mut facts = Vec::with_capacity(book.len());
    // The chapter each game, by number, ended up in.
    let mut location = Vec::with_capacity(book.len());
    for (index, (title, members)) in chapters.iter().enumerate() {
        let mut sections = Vec::with_capacity(members.len());
        for &member in members {
            order.push(member);
            location.push(index + 1);
            let game = &mut book[member];
            // Before the game is hashed, so that a change of spacing shows in
            // its content.
            space_diagrams(game, spec.auto_diagram_every);
            let entry = plan.set_game(game, order.len(), cache.as_deref_mut())?;
            diagram_count += entry.diagram_count;
            for (href, svg) in entry.diagrams {
                diagrams.entry(href).or_insert(svg);
            }
            facts.push(entry.facts);
            sections.push(if spec.translation_mode {
                let header = format!("</header>{}", snapshot_svg(game));
                entry.html.replacen("</header>", &header, 1)
            } else {
                entry.html
            });
        }
        let href = format!("Text/chapter_{:03}.xhtml", index + 1);
        builder.add(BookFile::page(href, chapter(index + 1, title, &sections, spec)));
    }
    let unique_diagrams = diagrams.len();
    for (href, svg) in diagrams {
        builder.add(BookFile::new(href, svg));
    }

    let href_for = |number: usize| {
        let chapter = number.checked_sub(1).and_then(|at| location.get(at)).unwrap_or(&1);
        format!("chapter_{chapter:03}.xhtml#game-{number:03}")
    };
    if !spec.indexes.is_empty() {
        // The indexes number the games as the book does.
        let ordered: Vec<Game> = order.iter().map(|&member| book[member].clone()).collect();
        for kind in &spec.indexes {
            let entries = indexes::entries(kind, &ordered, &spec.aliases(), true, Some(&facts))?;
            let page = indexes::page(kind, "", &entries, &href_for);
            builder.add(BookFile::page(format!("Text/index_{kind}.xhtml"), page));
        }
    }

    // The one place where the chosen size becomes a width on the page. A rule of
    // the stylesheet wins over the size the SVG states, so the two have to agree.
    let mut stylesheet = template.css();
    if size_mm != 0.0 {
        let size = pystr::general(size_mm);
        stylesheet += &format!("\n.cb-diagram img {{ width: {size}mm; }}\n");
    }
    let mut embedded_fonts = Vec::new();
    let mut warnings = figurines.warnings;
    if !spec.translation_mode && mode.uses_font() {
        let assets = diagram_font(&font_choice, mode, &mut builder)?;
        stylesheet = stylesheet + "\n" + &assets.css;
        embedded_fonts.extend(assets.embedded);
        warnings.extend(assets.warnings);
    }
    if let Some(family) = figurines.embedded {
        stylesheet = stylesheet + "\n" + &figurines.css;
        embedded_fonts.push(family);
    }
    builder.add(BookFile::new("Styles/chessbook.css", stylesheet));

    if spec.keep_source {
        for (index, game) in book.iter().enumerate() {
            let href = format!("chess/games/game_{:04}.pgn", index + 1);
            builder.add(BookFile::new(href, game_to_pgn(game, 80)));
        }
        let project = json::pretty(&spec.to_project()) + "\n";
        builder.add(BookFile::new("chess/project.json", project));
    }

    Ok(BuiltBook {
        files: builder.build().0,
        game_count: book.len(),
        chapter_count: chapters.len(),
        diagram_count,
        unique_diagrams,
        index_count: spec.indexes.len(),
        embedded_fonts,
        warnings,
        cache_stats: cache.map_or_else(
            || json!({}),
            |cache| {
                cache.prune();
                cache.stats()
            },
        ),
    })
}

impl Plan<'_> {
    /// One game's XHTML, diagrams and facts, from the cache where it has them.
    fn set_game(
        &self,
        game: &mut Game,
        number: usize,
        mut cache: Option<&mut BuildCache>,
    ) -> Result<CacheEntry> {
        let mut key = String::new();
        if let Some(cache) = cache.as_deref_mut() {
            key = BuildCache::key(&game_digest(game), number, &self.fingerprint);
            if let Some(entry) = cache.get(&key) {
                game.eco.clone_from(&entry.eco);
                game.opening_name.clone_from(&entry.opening_name);
                return Ok(entry.clone());
            }
        }
        classify(game, self.eco);
        let mut diagrams = Texts::new();
        let mut figure = |fen: &str| self.figure(fen, &mut diagrams);
        let renderer: Option<Renderer> =
            if self.spec.translation_mode { None } else { Some(&mut figure) };
        let result = typeset_game(game, number, &self.typeset, renderer)?;
        let entry = CacheEntry {
            html: result.html,
            diagram_count: result.diagram_fens.len(),
            diagrams,
            eco: game.eco.clone(),
            opening_name: game.opening_name.clone(),
            facts: GameFacts::derive(game),
        };
        if let Some(cache) = cache {
            cache.put(key, entry.clone());
        }
        Ok(entry)
    }

    fn figure(&self, fen: &str, diagrams: &mut Texts) -> Result<String> {
        let (parts, shown) = figure_parts(fen, self.mode, &self.font, &self.svg, diagrams)?;
        let turn = side_to_move(fen);
        let (mode, shown) = (self.mode.name(), xml_escape(&shown));
        let side = if turn == 'b' { "Black" } else { "White" };
        Ok(format!(
            r#"<figure class="cb-diagram" data-fen="{shown}" data-stm="{turn}" data-mode="{mode}">{parts}<figcaption class="cb-diagram-caption"><span class="cb-stm-marker" aria-label="{side} to move"></span></figcaption></figure>"#
        ))
    }
}

/// A digest of every option that changes a single game's output.
///
/// Title, author, chapters and indexes are left out: they cannot, and with them
/// every game would be set again when a book is renamed. The figurine family is
/// the one that was embedded, not the wish for one, or a cache would serve the
/// markup of a font that has since been uninstalled.
fn fingerprint(spec: &BookSpec, template: &Template, size: &Number, family: &str) -> String {
    let truth = |flag: bool| if flag { "True" } else { "False" };
    let number = |number: &Number| match number.as_i64() {
        Some(whole) => whole.to_string(),
        None => json::float(number.as_f64().unwrap_or(0.0)),
    };
    let parts = [
        &CACHE_INPUTS_VERSION.to_string(),
        &spec.template,
        &spec.notation_language,
        truth(spec.figurine),
        family,
        &spec.castling,
        &spec.diagram_mode,
        &number(size),
        &spec.diagram_orientation,
        truth(spec.diagram_coordinates),
        &spec.auto_diagram_every.to_string(),
        &spec.font_profile,
        &spec.font_border,
        &spec.classify_eco,
        &template.max_variation_depth.to_string(),
        truth(true),
    ];
    sha256_hex(parts.join("\x1f").as_bytes())[..16].into()
}

/// Fills in a game's ECO code. A published source usually knows its own opening
/// better than the table does, so its code stays unless it is to be overridden.
fn classify(game: &mut Game, mode: ClassifyEco) {
    let has_code = game.eco.as_ref().is_some_and(|code| !code.is_empty());
    if mode == ClassifyEco::Never || mode == ClassifyEco::Missing && has_code {
        return;
    }
    let found = classify_game(game, false);
    if found.is_known() {
        game.eco = Some(found.code);
        if game.opening_name.as_ref().is_none_or(String::is_empty) {
            game.opening_name = Some(found.name);
        }
    }
}

/// Marks main-line moves for a diagram at a fixed spacing. The ones the PGN
/// asked for stay where they are, and the count starts again at each, so that
/// two never land side by side.
fn space_diagrams(game: &mut Game, every: i64) {
    if every <= 0 {
        return;
    }
    let mut since = 0;
    for mv in &mut game.moves {
        since += 1;
        if mv.diagram.is_none() && since >= every {
            mv.diagram = Some(DiagramRequest::new("auto"));
        }
        if mv.diagram.is_some() {
            since = 0;
        }
    }
}

fn chapter(index: usize, title: &str, sections: &[String], spec: &BookSpec) -> String {
    let heading = match title {
        "" => String::new(),
        title => format!("<h1 class=\"cb-chapter-title\">{}</h1>\n", xml_escape(title)),
    };
    let body = format!(
        "<section class=\"cb-chapter\" id=\"chapter-{index}\">\n{heading}{}\n</section>",
        sections.join("\n")
    );
    let label = if title.is_empty() { &spec.title } else { title };
    document(&language_attributes(&spec.language), label, &body)
}
