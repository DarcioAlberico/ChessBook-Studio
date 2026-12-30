//! The replacements that are a function in Python, which the user writes and
//! Sigil keeps in a file.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sigil_chess::json::{Get, Value, json, pretty};

use crate::python::{Python, run};
use crate::search::Groups;

/// The file of the user they are in.
const FILE: &str = "replace_functions.json";

/// What asks Python for the replacements.
const CODE: &str = include_str!("python/functions.py");

/// How long all the replacements of a search may take.
const LIMIT: Duration = Duration::from_secs(60);

/// What a new one does: it leaves everything as it is.
pub const EMPTY: &str = "def replace(match, number, file_name, metadata, data):\n\tif match:\n\t\t\
                         return match.group(0)";

/// The ones that Sigil begins with.
const CASES: [&str; 5] = ["uppercase", "lowercase", "capitalize", "titlecase", "swapcase"];

/// The code of each, by name.
pub type Functions = BTreeMap<String, String>;

/// The function that a replacement is the name of.
pub fn named(replacement: &str) -> Option<&str> {
    replacement.trim().strip_prefix("\\F<")?.strip_suffix('>')
}

/// The replacement that calls it.
pub fn call(name: &str) -> String {
    format!("\\F<{name}>")
}

fn file(user: &Path) -> PathBuf {
    user.join(FILE)
}

fn first_ones() -> Functions {
    let names =
        CASES.into_iter().flat_map(|name| [name.to_string(), format!("{name}_ignore_tags")]);
    let code = |name: String| {
        let code = format!(
            "def replace(match, number, file_name, metadata, data):\n\tif match:\n\t\treturn \
             replace_{name}(match, number, file_name, metadata, data)\n"
        );
        (name, code)
    };
    names.map(code).collect()
}

/// The ones of the user, or the ones of Sigil if there is no file yet.
pub fn read(user: &Path) -> Result<Functions, String> {
    let path = file(user);
    let explain = |error: String| format!("{}: {error}", path.display());
    let text = match std::fs::read_to_string(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(first_ones()),
        text => text.map_err(|error| explain(error.to_string()))?,
    };
    let kept: Value = text.parse().map_err(|error| explain(format!("{error}")))?;
    let kept = kept.as_object().ok_or_else(|| explain("?".into()))?;
    let code = |(name, code): (&String, &Value)| Some((name.clone(), code.as_str()?.to_string()));
    Ok(kept.iter().filter_map(code).collect())
}

pub fn write(user: &Path, functions: &Functions) -> Result<(), String> {
    let path = file(user);
    let explain = |error: std::io::Error| format!("{}: {error}", path.display());
    std::fs::create_dir_all(user).map_err(explain)?;
    // The old one is whole until the new one is.
    let new = path.with_extension(format!("{}.new", std::process::id()));
    let written =
        std::fs::write(&new, pretty(&json!(functions))).and_then(|()| std::fs::rename(&new, &path));
    written.map_err(|error| {
        let _ = std::fs::remove_file(&new);
        explain(error)
    })
}

/// What was found in a file.
pub struct Found {
    pub path: String,
    pub text: String,
    pub all: Vec<Groups>,
}

/// Gives what a function has go in the place of each thing found.
pub fn replacements(
    python: &Python,
    (name, code): (&str, &str),
    metadata: &str,
    names: &[Option<String>],
    found: &[Found],
) -> Result<Vec<Vec<String>>, String> {
    let names = names.iter().enumerate();
    let names: BTreeMap<&str, usize> =
        names.filter_map(|(place, name)| Some((name.as_deref()?, place))).collect();
    let span = |group: &Option<Range<usize>>| match group {
        Some(range) => json!([range.start, range.end]),
        None => Value::Null,
    };
    let files: Vec<Value> = found
        .iter()
        .map(|found| {
            let all = found.all.iter().map(|groups| groups.iter().map(span).collect::<Vec<_>>());
            json!({"path": found.path, "text": found.text, "found": all.collect::<Vec<_>>()})
        })
        .collect();
    let request = json!({
        "name": name, "code": code, "metadata": metadata, "names": names, "files": files,
    });
    let start = Instant::now();
    let is_late = Cell::new(false);
    let is_stopped = || {
        is_late.set(start.elapsed() > LIMIT);
        is_late.get()
    };
    let done = run(python.say(CODE), request.to_string().into_bytes(), is_stopped, |_| ());
    let done = done.map_err(|error| format!("{}: {error}", python.program().display()))?;
    let done = done.ok_or("The function takes too long.")?;
    let reply: Value = String::from_utf8_lossy(&done.said)
        .parse()
        .map_err(|_| done.complained.trim().to_string())?;
    if let Some(error) = reply.some_text("error") {
        return Err(error);
    }
    let files: Vec<Vec<String>> = reply
        .list("files")
        .iter()
        .map(|file| file.as_array().into_iter().flatten().map(text_of).collect())
        .collect();
    let is_whole = files.len() == found.len()
        && files.iter().zip(found).all(|(new, found)| new.len() == found.all.len());
    if is_whole { Ok(files) } else { Err(done.complained) }
}

fn text_of(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::python::tests::python;
    use crate::search::{Mode, Query};

    fn replaced(code: &str, pattern: &str, texts: &[&str]) -> Option<Result<String, String>> {
        let python = python()?;
        let query = Query { text: pattern.into(), mode: Mode::Regex, ..Query::default() };
        let finder = query.compile().unwrap();
        let found = |(place, text): (usize, &&str)| Found {
            path: format!("{place}.xhtml"),
            text: text.to_string(),
            all: finder.found(text, 0..text.len()).unwrap(),
        };
        let found: Vec<Found> = texts.iter().enumerate().map(found).collect();
        let done = replacements(&python, ("minha", code), "<metadata/>", &finder.names(), &found);
        Some(done.map(|files| files.iter().map(|new| new.join("|")).collect::<Vec<_>>().join("/")))
    }

    #[test]
    fn the_functions_of_sigil_change_the_case() {
        let functions = first_ones();
        assert_eq!(functions.len(), 10);
        let texts = ["é o rei<b class='x'>rei</b>"];
        let Some(done) = replaced(&functions["uppercase"], "rei|é", &texts) else { return };
        assert_eq!(done.unwrap(), "É|REI|REI");
        let done = replaced(&functions["uppercase_ignore_tags"], "<b.*</b>", &texts);
        assert_eq!(done.unwrap().unwrap(), "<b class='x'>REI</b>");
        let done = replaced(&functions["uppercase"], "o (r)ei", &texts);
        assert_eq!(done.unwrap().unwrap(), "o Rei", "only the group");
    }

    #[test]
    fn a_function_is_told_all_that_was_found() {
        let code = "def replace(match, number, file_name, metadata, data):\n\
                    \tprint('nada')\n\
                    \tdata['n'] = data.get('n', 0) + 1\n\
                    \treturn '%s %d %d %s %s %s %s' % (file_name, number, data['n'], \
                    match['casa'], match.span('casa'), match.groups(), match.expand(r'\\1-\\g<casa>'))";
        let Some(done) = replaced(code, "(x)?(?<casa>[a-h][1-8])", &["é♞ xe4", "d5"]) else {
            return;
        };
        let first = "0.xhtml 1 1 e4 (4, 6) ('x', 'e4') x-e4";
        assert_eq!(done.unwrap(), format!("{first}/1.xhtml 2 2 d5 (0, 2) (None, 'd5') -d5"));
    }

    #[test]
    fn a_mistake_is_told_with_its_line() {
        let code = "def replace(match, number, file_name, metadata, data):\n\treturn nada";
        let Some(done) = replaced(code, "a", &["a"]) else { return };
        assert_eq!(done.unwrap_err(), "NameError: name 'nada' is not defined (line 2)");
        assert!(replaced("def (", "a", &["a"]).unwrap().unwrap_err().starts_with("SyntaxError"));
    }

    #[test]
    fn the_file_is_the_one_of_sigil() {
        let folder = std::env::temp_dir().join(format!("studio-functions-{}", std::process::id()));
        assert_eq!(read(&folder).unwrap(), first_ones());
        let mine = Functions::from([("é".to_string(), EMPTY.to_string())]);
        write(&folder, &mine).unwrap();
        assert_eq!(read(&folder).unwrap(), mine);
        std::fs::write(file(&folder), "{").unwrap();
        assert!(read(&folder).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(named(&call("a b")), Some("a b"));
        assert_eq!((named("\\F<a"), named("a")), (None, None));
    }
}
