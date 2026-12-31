//! What the document type says about how a page should be shown.

use crate::abi::Quirks;
use crate::lexer::Doctype;

/// Public identifiers of old pages, in whatever case.
const QUIRKS_PUBLIC: &[&str] = &[
    "+//Silmaril//dtd html Pro v0r11 19970101//",
    "-//AdvaSoft Ltd//DTD HTML 3.0 asWedit + extensions//",
    "-//AS//DTD HTML 3.0 asWedit + extensions//",
    "-//IETF//DTD HTML 2.0 Level 1//",
    "-//IETF//DTD HTML 2.0 Level 2//",
    "-//IETF//DTD HTML 2.0 Strict Level 1//",
    "-//IETF//DTD HTML 2.0 Strict Level 2//",
    "-//IETF//DTD HTML 2.0 Strict//",
    "-//IETF//DTD HTML 2.0//",
    "-//IETF//DTD HTML 2.1E//",
    "-//IETF//DTD HTML 3.0//",
    "-//IETF//DTD HTML 3.2 Final//",
    "-//IETF//DTD HTML 3.2//",
    "-//IETF//DTD HTML 3//",
    "-//IETF//DTD HTML Level 0//",
    "-//IETF//DTD HTML Level 1//",
    "-//IETF//DTD HTML Level 2//",
    "-//IETF//DTD HTML Level 3//",
    "-//IETF//DTD HTML Strict Level 0//",
    "-//IETF//DTD HTML Strict Level 1//",
    "-//IETF//DTD HTML Strict Level 2//",
    "-//IETF//DTD HTML Strict Level 3//",
    "-//IETF//DTD HTML Strict//",
    "-//IETF//DTD HTML//",
    "-//Metrius//DTD Metrius Presentational//",
    "-//Microsoft//DTD Internet Explorer 2.0 HTML Strict//",
    "-//Microsoft//DTD Internet Explorer 2.0 HTML//",
    "-//Microsoft//DTD Internet Explorer 2.0 Tables//",
    "-//Microsoft//DTD Internet Explorer 3.0 HTML Strict//",
    "-//Microsoft//DTD Internet Explorer 3.0 HTML//",
    "-//Microsoft//DTD Internet Explorer 3.0 Tables//",
    "-//Netscape Comm. Corp.//DTD HTML//",
    "-//Netscape Comm. Corp.//DTD Strict HTML//",
    "-//O'Reilly and Associates//DTD HTML 2.0//",
    "-//O'Reilly and Associates//DTD HTML Extended 1.0//",
    "-//O'Reilly and Associates//DTD HTML Extended Relaxed 1.0//",
    "-//SoftQuad Software//DTD HoTMetaL PRO 6.0::19990601::)extensions to HTML 4.0//",
    "-//SoftQuad//DTD HoTMetaL PRO 4.0::19971010::extensions to HTML 4.0//",
    "-//Spyglass//DTD HTML 2.0 Extended//",
    "-//SQ//DTD HTML 2.0 HoTMetaL + extensions//",
    "-//Sun Microsystems Corp.//DTD HotJava HTML//",
    "-//Sun Microsystems Corp.//DTD HotJava Strict HTML//",
    "-//W3C//DTD HTML 3 1995-03-24//",
    "-//W3C//DTD HTML 3.2 Draft//",
    "-//W3C//DTD HTML 3.2 Final//",
    "-//W3C//DTD HTML 3.2//",
    "-//W3C//DTD HTML 3.2S Draft//",
    "-//W3C//DTD HTML 4.0 Frameset//",
    "-//W3C//DTD HTML 4.0 Transitional//",
    "-//W3C//DTD HTML Experimental 19960712//",
    "-//W3C//DTD HTML Experimental 970421//",
    "-//W3C//DTD W3 HTML//",
    "-//W3O//DTD W3 HTML 3.0//",
    "-//WebTechs//DTD Mozilla HTML 2.0//",
    "-//WebTechs//DTD Mozilla HTML//",
];

/// The same, but only in this case.
const QUIRKS_PUBLIC_EXACT: &[&str] =
    &["-//W3O//DTD W3 HTML Strict 3.0//EN//", "-/W3C/DTD HTML 4.0 Transitional/EN", "HTML"];

/// A system identifier of old pages.
const QUIRKS_SYSTEM: &str = "http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd";

/// Public identifiers of pages that are a little old.
const LIMITED_PUBLIC: &[&str] =
    &["-//W3C//DTD XHTML 1.0 Frameset//", "-//W3C//DTD XHTML 1.0 Transitional//"];

/// The same, but the page is an old one without a system identifier.
const LIMITED_WITH_SYSTEM: &[&str] =
    &["-//W3C//DTD HTML 4.01 Frameset//", "-//W3C//DTD HTML 4.01 Transitional//"];

/// Older document types that are correct: the public and the system identifier,
/// and whether the second one may be missing.
const CORRECT: &[(&str, &str, bool)] = &[
    ("-//W3C//DTD HTML 4.0//EN", "http://www.w3.org/TR/REC-html40/strict.dtd", true),
    ("-//W3C//DTD HTML 4.01//EN", "http://www.w3.org/TR/html4/strict.dtd", true),
    (
        "-//W3C//DTD XHTML 1.0 Strict//EN",
        "http://www.w3.org/TR/xhtml1/DTD/xhtml1-strict.dtd",
        false,
    ),
    ("-//W3C//DTD XHTML 1.1//EN", "http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd", false),
];

pub fn quirks(doctype: &Doctype) -> Quirks {
    let is = |identifier: &[u8], text: &str| identifier == text.as_bytes();
    let is_in = |list: &[&str]| {
        list.iter().any(|text| doctype.public.eq_ignore_ascii_case(text.as_bytes()))
    };
    let depends_on_system = is_in(LIMITED_WITH_SYSTEM);
    if doctype.forces_quirks
        || !is(&doctype.name, "html")
        || is_in(QUIRKS_PUBLIC)
        || QUIRKS_PUBLIC_EXACT.iter().any(|text| is(&doctype.public, text))
        || is(&doctype.system, QUIRKS_SYSTEM)
        || (depends_on_system && !doctype.has_system)
    {
        Quirks::Full
    } else if is_in(LIMITED_PUBLIC) || depends_on_system {
        Quirks::Limited
    } else {
        Quirks::None
    }
}

/// Whether the document type is written as it should. The standard also accepts
/// "about:legacy-compat", but the library in C did not.
pub fn is_correct(doctype: &Doctype) -> bool {
    if doctype.name != b"html" {
        return false;
    }
    let is_plain =
        !doctype.has_public && !(doctype.has_system && doctype.system == b"about:legacy-compat");
    is_plain
        || CORRECT.iter().any(|&(public, system, may_miss_system)| {
            doctype.public == public.as_bytes()
                && (may_miss_system || doctype.has_system)
                && doctype.system == system.as_bytes()
        })
}
