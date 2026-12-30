//! Packs what Sigil's translations say, without where each text is used,
//! which is most of what is in them, and gives the program its icon.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

use flate2::{Compression, write::DeflateEncoder};

/// Where they are, seen from here.
const FOLDER: &str = "../../../src/Resource_Files/ts";
const ICON: &str = "../../../src/Resource_Files/icon/app_icons_alt/app.ico";
const NAME: &str = "ChessBook Studio";

/// A text without what says its key in a menu: the `&` before a letter, or the
/// whole `(&F)` of a language whose own letters are no keys.
fn plain(text: &str) -> String {
    let mut text = text.to_string();
    while let Some(start) = text.find("(&") {
        let Some(end) = text[start..].find(')') else { break };
        if text[start + 2..start + end].chars().count() != 1 {
            break;
        }
        text.replace_range(start..=start + end, "");
    }
    text.replace('&', "").trim_end_matches(' ').to_string()
}

/// Each text and its translation, in the order of the file.
fn messages(path: &Path) -> Vec<(String, String)> {
    let source = fs::read_to_string(path).unwrap();
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let document = roxmltree::Document::parse_with_options(&source, options).unwrap();
    let text = |message: roxmltree::Node, name| {
        let node = message.children().find(|child| child.has_tag_name(name))?;
        let text = node.text().filter(|text| !text.trim().is_empty())?;
        // What is not finished, or no longer there, has a type.
        node.attribute("type").is_none().then(|| plain(text))
    };
    let messages = document.descendants().filter(|node| node.has_tag_name("message"));
    messages
        .filter_map(|message| Some((text(message, "source")?, text(message, "translation")?)))
        .collect()
}

/// What Windows shows of the program: its icon, and its name and version.
fn dress() {
    println!("cargo::rerun-if-changed={ICON}");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(ICON).set("ProductName", NAME).set("FileDescription", NAME);
    resource.compile().unwrap();
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        dress();
    }
    println!("cargo::rerun-if-changed={FOLDER}");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut places: Vec<PathBuf> =
        fs::read_dir(FOLDER).unwrap().map(|entry| entry.unwrap().path()).collect();
    places.sort();
    let mut list = String::from("[\n");
    for place in places {
        let name = place.file_name().unwrap().to_str().unwrap();
        let Some(locale) = name.strip_prefix("sigil_").and_then(|name| name.strip_suffix(".ts"))
        else {
            continue;
        };
        // What this project adds to Sigil has a file of its own.
        let own = place.with_file_name(format!("chessbook_{locale}.ts"));
        let mut all = messages(&place);
        if own.is_file() {
            all.extend(messages(&own));
        }
        let mut seen = HashSet::new();
        all.retain(|(text, translation)| seen.insert(text.clone()) && text != translation);
        let packed = output.join(locale);
        let mut file = DeflateEncoder::new(File::create(&packed).unwrap(), Compression::best());
        for (text, translation) in all {
            write!(file, "{text}\0{translation}\0").unwrap();
        }
        file.finish().unwrap();
        writeln!(list, "({locale:?}, include_bytes!({:?})),", packed.to_str().unwrap()).unwrap();
    }
    list.push(']');
    fs::write(output.join("languages.rs"), list).unwrap();
}
