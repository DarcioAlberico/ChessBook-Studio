//! Where the files of a new book go, as the user drew it for all books or for
//! one.

use std::collections::BTreeMap;

use crate::{Kind, kind, path};

/// What a file is called that only shows where the ones of its kind go.
const MARKER: &str = "marker.";

/// How Sigil lays out a book.
const USUAL: [&str; 10] = [
    "OEBPS/content.opf",
    "OEBPS/Text/marker.xhtml",
    "OEBPS/Styles/marker.css",
    "OEBPS/Fonts/marker.otf",
    "OEBPS/Images/marker.jpg",
    "OEBPS/Audio/marker.mp3",
    "OEBPS/Video/marker.mp4",
    "OEBPS/Misc/marker.xml",
    "OEBPS/toc.ncx",
    "OEBPS/Text/nav.xhtml",
];

/// What a layout may have, with the name that stands for it. The last one is of
/// an EPUB 3 alone, as the scripts are.
pub const PARTS: [(&str, &str); 11] = [
    ("Xhtml files", "marker.xhtml"),
    ("Style files", "marker.css"),
    ("Image files", "marker.jpg"),
    ("Font files", "marker.otf"),
    ("Audio files", "marker.mp3"),
    ("Video files", "marker.mp4"),
    ("Javascript files", "marker.js"),
    ("Misc files", "marker.xml"),
    ("OPF file", "content.opf"),
    ("NCX file", "toc.ncx"),
    ("Nav file", "nav.xhtml"),
];

/// The paths of the files that are, and of the markers of the ones to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout(pub Vec<String>);

impl Layout {
    pub fn usual(is_epub3: bool) -> Layout {
        let is_of_it = |path: &&str| match Role::of(path) {
            Role::Nav => is_epub3,
            Role::Ncx => !is_epub3,
            _ => true,
        };
        Layout(USUAL.into_iter().filter(is_of_it).map(str::to_string).collect())
    }

    /// What is wrong with it, in English.
    pub fn problems(&self, is_epub3: bool) -> Vec<&'static str> {
        let count = |role| self.0.iter().filter(|path| Role::of(path) == role).count();
        let of = |kind| count(Role::Marker(kind));
        let checks = [
            (count(Role::Opf) == 1, "A single OPF file is required."),
            (of(Kind::Chapter) > 0, "At least one xhtml marker must exist."),
            (of(Kind::Image) > 0, "At least one image marker must exist."),
            (of(Kind::Style) > 0, "At least one css marker must exist."),
            (is_epub3 || count(Role::Ncx) == 1, "A single NCX file is required."),
            (!is_epub3 || count(Role::Nav) == 1, "A single NAV file is required."),
        ];
        checks.into_iter().filter(|(is_well, _)| !is_well).map(|(_, said)| said).collect()
    }

    /// The first file that is this.
    pub(crate) fn find(&self, role: Role) -> Option<&str> {
        self.0.iter().map(String::as_str).find(|path| Role::of(path) == role)
    }

    /// The folders with a marker for chapters, in their order.
    pub(crate) fn chapters(&self) -> impl Iterator<Item = &str> {
        let markers = self.0.iter().filter(|it| Role::of(it) == Role::Marker(Kind::Chapter));
        markers.map(|path| path::folder(path))
    }

    /// The folder for the files of each kind, the first it has a marker for.
    pub(crate) fn homes(&self) -> BTreeMap<Kind, String> {
        let mut homes = BTreeMap::new();
        for path in &self.0 {
            if let Role::Marker(kind) = Role::of(path) {
                homes.entry(kind).or_insert_with(|| path::folder(path).to_string());
            }
        }
        homes
    }
}

/// What a path of a layout stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Marker(Kind),
    Opf,
    Ncx,
    Nav,
    /// Nothing a layout has.
    Unknown,
}

impl Role {
    pub fn of(path: &str) -> Role {
        let is_marker = path::name(path).starts_with(MARKER);
        match Kind::of(path, None) {
            kind if is_marker => Role::Marker(kind),
            Kind::Package => Role::Opf,
            Kind::Contents => Role::Ncx,
            Kind::Chapter if kind::media_type(path) == "application/xhtml+xml" => Role::Nav,
            _ => Role::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_that_lacks_something_says_what() {
        for is_epub3 in [false, true] {
            assert!(Layout::usual(is_epub3).problems(is_epub3).is_empty());
        }
        let old = Layout::usual(false);
        assert_eq!(old.problems(true), ["A single NAV file is required."]);
        let layout = Layout(["a.opf", "b/c.opf", "marker.xhtml"].map(String::from).into());
        assert_eq!(layout.problems(false).len(), 4);
        // Each name in the menu is what it says it is.
        let roles: Vec<_> = PARTS.iter().map(|(_, name)| Role::of(name)).collect();
        assert_eq!(roles[8..], [Role::Opf, Role::Ncx, Role::Nav]);
        assert_eq!(roles[6..8], [Role::Marker(Kind::Script), Role::Marker(Kind::Other)]);
    }
}
