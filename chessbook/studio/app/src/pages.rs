//! The book as a small web site for the preview: what is at each address, and
//! where a link leads.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use studio_book::{Book, path};

/// Where the web view finds the book. Windows has no addresses of a scheme of
/// one's own, so there the web view answers for a host instead.
#[cfg(windows)]
pub const ORIGIN: &str = "http://book.localhost/";
#[cfg(not(windows))]
pub const ORIGIN: &str = "book://localhost/";

/// Keeps the page to the book, unless the user says otherwise: that it may
/// fetch what is outside, or run the scripts it has.
pub fn policy(is_online: bool, runs_scripts: bool) -> String {
    let outside = if is_online { " https: http:" } else { "" };
    let own = format!("'self' book: data: blob:{outside}");
    let (scripts, connections) = if runs_scripts {
        (format!("{own} 'unsafe-inline' 'unsafe-eval'"), own.as_str())
    } else {
        ("'none'".into(), "'none'")
    };
    format!(
        "default-src {own}; style-src {own} 'unsafe-inline'; script-src {scripts}; \
         connect-src {connections}; frame-src 'self' book:{outside}; form-action 'none'"
    )
}

#[derive(Clone, Default)]
pub struct Pages(Arc<Mutex<HashMap<String, File>>>);

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub media_type: String,
    pub data: Arc<[u8]>,
}

/// Where a link of the page leads.
#[derive(Debug, PartialEq)]
pub enum Link {
    /// A file and the mark inside it, which may be empty.
    File(String, String),
    Outside(String),
}

impl Pages {
    /// Takes the book as it is now.
    pub fn update(&self, book: &Book) {
        let files = book
            .paths()
            .filter_map(|path| {
                let media_type = book.media_type(path).to_string();
                Some((path.to_string(), File { media_type, data: book.bytes(path)? }))
            })
            .collect();
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = files;
    }

    /// Has the web view find something that is not in the book, until the book is
    /// taken again.
    pub fn lend(&self, path: &str, media_type: &str, data: Vec<u8>) {
        let file = File { media_type: media_type.into(), data: data.into() };
        self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(path.into(), file);
    }

    /// Lets go of what was lent under `place`.
    pub fn take_back(&self, place: &str) {
        let mut files = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        files.retain(|path, _| !path.starts_with(place));
    }

    /// The file at an address path such as `/O/a%20b.xhtml`.
    pub fn file(&self, address: &str) -> Option<File> {
        let path = path::decode(address.trim_start_matches('/'));
        self.0.lock().unwrap_or_else(PoisonError::into_inner).get(&path).cloned()
    }
}

pub fn address(path: &str, mark: &str) -> String {
    let hash = if mark.is_empty() { "" } else { "#" };
    format!("{ORIGIN}{}{hash}{mark}", path::encode(path))
}

pub fn link(address: &str) -> Link {
    match address.strip_prefix(ORIGIN) {
        Some(inside) => {
            let (file, mark) = inside.split_once('#').unwrap_or((inside, ""));
            let file = file.split('?').next().unwrap_or_default();
            Link::File(path::decode(file), mark.to_string())
        }
        None => Link::Outside(address.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_keeps_to_the_book_unless_the_user_says_otherwise() {
        let shut = policy(false, false);
        assert!(shut.contains("script-src 'none'; connect-src 'none'") && !shut.contains("http"));
        let online = policy(true, false);
        assert!(online.contains("script-src 'none'") && online.contains("blob: https: http:;"));
        let runs = policy(false, true);
        assert!(runs.contains("script-src 'self' book:") && !runs.contains("http"));
    }

    #[test]
    fn what_was_lent_is_let_go() {
        let pages = Pages::default();
        pages.lend("impresso/", "text/html", b"a".to_vec());
        pages.lend("impresso/I/d.svg", "image/svg+xml", b"b".to_vec());
        pages.lend("outro", "text/css", b"c".to_vec());
        assert!(pages.file("/impresso/I/d.svg").is_some());
        pages.take_back("impresso/");
        assert!(pages.file("/impresso/").is_none() && pages.file("/impresso/I/d.svg").is_none());
        assert!(pages.file("/outro").is_some());
    }

    #[test]
    fn a_link_leads_to_the_file_whose_address_it_is() {
        let path = "O/Capítulo 1%.xhtml";
        assert_eq!(link(&address(path, "nota")), Link::File(path.into(), "nota".into()));
        assert_eq!(link("https://lichess.org/"), Link::Outside("https://lichess.org/".into()));
    }
}
