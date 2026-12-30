//! The fonts of the system.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use fontdb::{Database, Family, Query, Source};

/// Going through all of them may take a second.
static ALL: OnceLock<Database> = OnceLock::new();

fn all() -> &'static Database {
    ALL.get_or_init(|| {
        let mut fonts = Database::new();
        fonts.load_system_fonts();
        fonts
    })
}

/// Begins to look for them, for [`families`] to have an answer later.
pub fn look() {
    if ALL.get().is_none() {
        std::thread::spawn(all);
    }
}

/// The names of the ones there are, and whether all their letters are as wide,
/// if they were all seen already.
pub fn families() -> Option<Vec<(String, bool)>> {
    let names = ALL.get()?.faces();
    let names = names.filter_map(|face| Some((face.families.first()?.0.clone(), face.monospaced)));
    // What begins so is for vertical text.
    let names: BTreeMap<String, bool> =
        names.filter(|(name, _)| !name.starts_with(['@', '.'])).collect();
    Some(names.into_iter().collect())
}

/// The file of a font, and which of the fonts in it.
pub fn find(family: &str) -> Option<(PathBuf, u32)> {
    let fonts = all();
    let id = fonts.query(&Query { families: &[Family::Name(family)], ..Query::default() })?;
    match fonts.face_source(id)? {
        (Source::File(path) | Source::SharedFile(path, _), index) => Some((path, index)),
        (Source::Binary(_), _) => None,
    }
}
