//! Arabic, for a window that draws every text from the left to the right. Each
//! word comes out right, but they have to be put the other way round.

/// How many letters fit in a line of the narrowest place for long texts. What
/// broke by itself would have its lines from the last to the first.
const LINE: usize = 70;

fn is_rtl(letter: char) -> bool {
    matches!(letter, '\u{590}'..='\u{8FF}' | '\u{200C}' | '\u{200D}' | '\u{FB1D}'..='\u{FEFC}')
}

/// What stands beside a word and is not of its script.
fn is_mark(letter: char) -> bool {
    ".,:;!?…()[]\"«»".contains(letter)
}

/// The marks of Arabic, which come out right beside its words only.
fn is_own_mark(letter: char) -> bool {
    "،؛؟".contains(letter)
}

fn mirrored(marks: &str) -> impl Iterator<Item = char> {
    marks.chars().rev().map(|mark| match mark {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '«' => '»',
        '»' => '«',
        other => other,
    })
}

/// A line with its words where someone who reads from the right expects them.
fn turned(line: &str) -> String {
    let mut groups: Vec<(bool, String)> = Vec::new();
    for word in line.split(' ') {
        let is_foreign = !word.contains(|it| is_rtl(it) && !is_own_mark(it))
            && word.contains(char::is_alphanumeric);
        match groups.last_mut() {
            // Words of another script go on in their own order.
            Some((true, group)) if is_foreign => *group = format!("{group} {word}"),
            _ => groups.push((is_foreign, word.to_string())),
        }
    }
    let groups = groups.iter().rev().map(|(is_foreign, group)| {
        let is_mark = |letter| is_mark(letter) || *is_foreign && is_own_mark(letter);
        let rest = group.trim_start_matches(is_mark);
        let before = &group[..group.len() - rest.len()];
        let word = rest.trim_end_matches(is_mark);
        let after = &rest[word.len()..];
        mirrored(after).chain(word.chars()).chain(mirrored(before)).collect::<String>()
    });
    groups.collect::<Vec<_>>().join(" ")
}

pub fn drawn(text: &str) -> String {
    if !text.contains(is_rtl) {
        return text.to_string();
    }
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            if !line.is_empty() && line.chars().count() + word.chars().count() >= LINE {
                lines.push(turned(&line));
                line.clear();
            } else if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        lines.push(turned(&line));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_go_from_the_right() {
        assert_eq!(drawn("Save As..."), "Save As...");
        assert_eq!(drawn("حفظ بإسم..."), "...بإسم حفظ");
        assert_eq!(drawn("تصدير PGN..."), "...PGN تصدير");
        assert_eq!(drawn("ملف (Style Sheet) جديد"), "جديد (Style Sheet) ملف");
        assert_eq!(drawn("السطر %1، العمود %2"), "%2 العمود ،%1 السطر");
    }

    #[test]
    fn a_long_text_keeps_its_first_line_first() {
        let text = drawn(&format!("أول {}آخر", "كلمة ".repeat(20)));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("أول") && lines[1].starts_with("آخر"));
    }
}
