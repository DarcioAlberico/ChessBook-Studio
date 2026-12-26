//! What a file of the book is.

/// In the order the files are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Chapter,
    Style,
    Image,
    /// An image that is also source to edit.
    Drawing,
    Font,
    Audio,
    Video,
    Script,
    Other,
    Package,
    Contents,
}

impl Kind {
    pub fn of(path: &str, declared: Option<&str>) -> Kind {
        // The extension answers when the declared type says nothing known.
        let types = [declared.unwrap_or(""), media_type(path)];
        types.into_iter().find_map(Kind::from_media_type).unwrap_or(Kind::Other)
    }

    fn from_media_type(media_type: &str) -> Option<Kind> {
        Some(match media_type {
            "application/xhtml+xml" | "text/html" | "application/x-dtbook+xml" => Kind::Chapter,
            "text/css" => Kind::Style,
            "image/svg+xml" => Kind::Drawing,
            "application/x-dtbncx+xml" => Kind::Contents,
            "application/oebps-package+xml" => Kind::Package,
            "text/javascript" | "application/javascript" | "application/ecmascript" => Kind::Script,
            "application/vnd.ms-opentype" => Kind::Font,
            other if other.starts_with("image/") => Kind::Image,
            other if other.starts_with("audio/") => Kind::Audio,
            other if other.starts_with("video/") => Kind::Video,
            other if other.starts_with("font/") || other.contains("font") => Kind::Font,
            _ => return None,
        })
    }
}

/// The type of a file nobody declared.
pub fn media_type(path: &str) -> &'static str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    match extension.to_ascii_lowercase().as_str() {
        "xhtml" | "html" | "htm" => "application/xhtml+xml",
        "css" => "text/css",
        "ncx" => "application/x-dtbncx+xml",
        "opf" => "application/oebps-package+xml",
        "xml" => "application/xml",
        "smil" => "application/smil+xml",
        "pls" => "application/pls+xml",
        "xpgt" => "application/vnd.adobe-page-template+xml",
        "js" => "text/javascript",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "avif" => "image/avif",
        "jxl" => "image/jxl",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "ttc" => "font/collection",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "aac" => "audio/aac",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mov" => "video/quicktime",
        "vtt" => "text/vtt",
        "ttml" => "application/ttml+xml",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "pgn" => "application/x-chess-pgn",
        "fen" => "text/x-fen",
        "epd" => "text/x-epd",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_declared_type_wins_when_it_is_a_known_one() {
        assert_eq!(Kind::of("a.xml", Some("application/xhtml+xml")), Kind::Chapter);
        assert_eq!(Kind::of("a.TTF", Some("application/octet-stream")), Kind::Font);
        assert_eq!(Kind::of("a.otf", Some("application/x-font-opentype")), Kind::Font);
        assert_eq!(Kind::of("pasta.v1/leia", None), Kind::Other);
    }
}
