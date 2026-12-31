//! The page as characters, with the place of each one.

use crate::abi::Position;

/// What stands for a character that cannot be there.
pub const REPLACEMENT: char = '\u{fffd}';

/// What can be wrong in a page. The numbers are those of the library in C.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ErrorKind {
    Utf8Invalid,
    Utf8Truncated,
    Utf8Null,
    NumericReferenceWithoutDigits,
    NumericReferenceWithoutSemicolon,
    NumericReferenceInvalid,
    NamedReferenceWithoutSemicolon,
    NamedReferenceInvalid,
    TagStartsWithQuestion,
    TagEof,
    TagInvalid,
    CloseTagEmpty,
    CloseTagEof,
    CloseTagInvalid,
    ScriptEof,
    AttributeNameEof,
    AttributeNameInvalid,
    AttributeDoubleQuoteEof,
    AttributeSingleQuoteEof,
    AttributeUnquotedEof,
    AttributeUnquotedRightBracket,
    AttributeUnquotedEquals,
    AttributeAfterEof,
    AttributeAfterInvalid,
    DuplicateAttribute,
    SolidusEof,
    SolidusInvalid,
    DashesOrDoctype,
    CommentEof,
    CommentInvalid,
    CommentBangAfterDoubleDash,
    CommentDashAfterDoubleDash,
    CommentEndBangEof = 33,
    DoctypeEof,
    DoctypeInvalid,
    DoctypeSpace,
    DoctypeRightBracket,
    DoctypeSpaceOrRightBracket,
    DoctypeEnd,
    Parser,
    UnacknowledgedSelfClosingTag,
}

pub struct Error {
    pub kind: ErrorKind,
    pub position: Position,
    /// Where it is in the bytes, or nowhere.
    pub at: Option<usize>,
}

/// The errors found so far, up to as many as were asked for.
pub struct Errors {
    pub found: Vec<Error>,
    /// Without a limit when it is not there.
    most: Option<usize>,
}

impl Errors {
    /// Keeps an error, and tells whether there was still room for it.
    pub fn add(&mut self, kind: ErrorKind, position: Position, at: Option<usize>) -> bool {
        let has_room = self.most.is_none_or(|most| self.found.len() < most);
        if has_room {
            self.found.push(Error { kind, position, at });
        }
        has_room
    }
}

pub struct Input<'a> {
    pub bytes: &'a [u8],
    /// Where the current character begins.
    pub at: usize,
    width: usize,
    /// The current character, or none at the end.
    pub current: Option<char>,
    pub position: Position,
    mark: (usize, Position),
    tab_stop: u32,
    pub errors: Errors,
}

/// Whether HTML does not want this character in a page.
pub fn is_forbidden(character: char) -> bool {
    let code = character as u32;
    matches!(code, 0x1..=0x8 | 0xb | 0xe..=0x1f | 0x7f..=0x9f | 0xfdd0..=0xfdef)
        || code & 0xfffe == 0xfffe
}

/// The character that begins these bytes, which are not empty, and how many
/// of them it takes. When there is none, says how many bytes are wrong and
/// whether the text ended in the middle of the character.
fn decode(bytes: &[u8]) -> Result<(char, usize), (usize, bool)> {
    if bytes[0] < 0x80 {
        return Ok((bytes[0] as char, 1));
    }
    let bytes = &bytes[..bytes.len().min(4)];
    let valid = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) if error.valid_up_to() > 0 => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default()
        }
        Err(error) => {
            return Err((error.error_len().unwrap_or(bytes.len()), error.error_len().is_none()));
        }
    };
    let character = valid.chars().next().unwrap_or(REPLACEMENT);
    Ok((character, character.len_utf8()))
}

impl<'a> Input<'a> {
    pub fn new(bytes: &'a [u8], tab_stop: u32, most_errors: Option<usize>) -> Self {
        let position = Position { line: 1, column: 1, offset: 0 };
        let mut input = Input {
            bytes,
            at: 0,
            width: 0,
            current: None,
            position,
            mark: (0, position),
            tab_stop: tab_stop.max(1),
            errors: Errors { found: Vec::new(), most: most_errors },
        };
        input.read();
        input
    }

    fn read(&mut self) {
        if self.at >= self.bytes.len() {
            (self.current, self.width) = (None, 0);
            return;
        }
        let wrong = match decode(&self.bytes[self.at..]) {
            Ok((mut character, width)) => {
                self.width = width;
                if character == '\r' {
                    // The end of a line is one character, however it is written,
                    // but the offset goes on counting the bytes.
                    if self.bytes.get(self.at + 1) == Some(&b'\n') {
                        self.at += 1;
                        self.position.offset = self.position.offset.wrapping_add(1);
                    }
                    character = '\n';
                }
                self.current = Some(character);
                if !is_forbidden(character) {
                    return;
                }
                ErrorKind::Utf8Invalid
            }
            Err((width, is_truncated)) => {
                self.width = width;
                if is_truncated { ErrorKind::Utf8Truncated } else { ErrorKind::Utf8Invalid }
            }
        };
        self.current = Some(REPLACEMENT);
        self.errors.add(wrong, self.position, Some(self.at));
    }

    pub fn next(&mut self) {
        // The place moves by the character that was read, so that what follows
        // a line break is in column 1 of the next line.
        self.position.offset = self.position.offset.wrapping_add(self.width as u32);
        match self.current {
            Some('\n') => {
                self.position.line += 1;
                self.position.column = 1;
            }
            Some('\t') => {
                self.position.column = (self.position.column / self.tab_stop + 1) * self.tab_stop;
            }
            Some(_) => self.position.column += 1,
            None => {}
        }
        self.at += self.width;
        self.read();
    }

    /// Goes past this text if it is what comes now.
    pub fn consume(&mut self, text: &[u8], is_case_sensitive: bool) -> bool {
        let is_there = self.bytes[self.at..].get(..text.len()).is_some_and(|there| {
            if is_case_sensitive { there == text } else { there.eq_ignore_ascii_case(text) }
        });
        if is_there {
            for _ in text {
                self.next();
            }
        }
        is_there
    }

    pub fn mark(&mut self) {
        self.mark = (self.at, self.position);
    }

    /// Goes back to the mark.
    pub fn reset(&mut self) {
        (self.at, self.position) = self.mark;
        self.read();
    }

    pub fn error(&mut self, kind: ErrorKind) {
        self.errors.add(kind, self.position, Some(self.at));
    }

    pub fn error_at_mark(&mut self, kind: ErrorKind) {
        self.errors.add(kind, self.mark.1, Some(self.mark.0));
    }
}
