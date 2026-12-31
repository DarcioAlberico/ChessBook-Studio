//! The page as tokens: tags, comments and characters. It follows the states of
//! "Tokenization" in the standard of HTML.

use crate::abi::{AttributeNamespace, Position};
use crate::input::{ErrorKind, Input, REPLACEMENT};
use crate::reference;
use crate::tag::Tag;

/// A piece of the page: where it begins and how many bytes it has.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Piece {
    /// Nowhere when the parser made up what this belongs to.
    pub at: Option<usize>,
    pub length: usize,
}

#[derive(Clone)]
pub struct Attribute {
    pub namespace: AttributeNamespace,
    pub name: Vec<u8>,
    pub original_name: Piece,
    pub value: Vec<u8>,
    pub original_value: Piece,
    pub name_start: Position,
    pub name_end: Position,
    pub value_start: Position,
    pub value_end: Position,
}

#[derive(Default)]
pub struct Doctype {
    pub name: Vec<u8>,
    pub public: Vec<u8>,
    pub system: Vec<u8>,
    pub has_public: bool,
    pub has_system: bool,
    pub forces_quirks: bool,
}

pub struct StartTag {
    pub tag: Tag,
    pub attributes: Vec<Attribute>,
    pub is_self_closing: bool,
}

pub enum Kind {
    Doctype(Doctype),
    Start(StartTag),
    End(Tag),
    Comment(Vec<u8>),
    Space(char),
    Character(char),
    CData(char),
    Null,
    Eof,
}

pub struct Token {
    pub kind: Kind,
    pub position: Position,
    pub original: Piece,
    /// The end that XHTML implies in `<a/>`, which is not written in the page.
    pub is_injected: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Data,
    RcData,
    RawText,
    Script,
    PlainText,
    ReferenceInData,
    ReferenceInRcData,
    TagOpen,
    EndTagOpen,
    TagName,
    /// After `<` in text that only its own end tag finishes.
    TextLt(TextKind),
    TextEndTagOpen(TextKind),
    TextEndTagName(TextKind),
    ScriptEscapedStart,
    ScriptEscapedStartDash,
    ScriptEscaped,
    ScriptEscapedDash,
    ScriptEscapedDashDash,
    ScriptEscapedLt,
    ScriptDoubleEscapedStart,
    ScriptDoubleEscaped,
    ScriptDoubleEscapedDash,
    ScriptDoubleEscapedDashDash,
    ScriptDoubleEscapedLt,
    ScriptDoubleEscapedEnd,
    BeforeAttributeName,
    AttributeName,
    AfterAttributeName,
    BeforeAttributeValue,
    AttributeValue(Quote),
    ReferenceInAttributeValue(Quote),
    AfterAttributeValueQuoted,
    SelfClosingStartTag,
    BogusComment,
    MarkupDeclaration,
    CommentStart,
    CommentStartDash,
    Comment,
    CommentEndDash,
    CommentEnd,
    CommentEndBang,
    Doctype,
    BeforeDoctypeName,
    DoctypeName,
    AfterDoctypeName,
    AfterDoctypeKeyword(Identifier),
    BeforeDoctypeIdentifier(Identifier),
    DoctypeIdentifier(Identifier, char),
    AfterDoctypePublic,
    BetweenDoctypePublicAndSystem,
    AfterDoctypeSystem,
    BogusDoctype,
    CData,
}

/// Text in which tags do not count.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TextKind {
    RcData,
    RawText,
    Script,
    ScriptEscaped,
}

impl TextKind {
    fn state(self) -> State {
        match self {
            TextKind::RcData => State::RcData,
            TextKind::RawText => State::RawText,
            TextKind::Script => State::Script,
            TextKind::ScriptEscaped => State::ScriptEscaped,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Quote {
    Double,
    Single,
    Unquoted,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Identifier {
    Public,
    System,
}

/// What a state did with a character.
enum Step {
    /// Goes on to the next one.
    Next,
    Emit(Token),
    /// A token in which something is wrong.
    EmitWrong(Token),
}

/// The tag that is being read.
struct TagState {
    /// The name, or the name or the value of an attribute.
    buffer: Vec<u8>,
    /// Where what is in the buffer begins.
    at: usize,
    start: Position,
    tag: Tag,
    attributes: Vec<Attribute>,
    /// The attribute is a repeated one, and its value does not matter.
    drops_next_value: bool,
    /// The last tag that was opened, to know which one ends a text.
    last_start: Tag,
    is_start: bool,
    is_self_closing: bool,
}

pub struct Lexer<'a> {
    pub input: Input<'a>,
    state: State,
    /// The current character is still to be read by the next state.
    reconsumes: bool,
    /// Whether the parser is in SVG or MathML, where there are CDATA sections.
    pub is_in_foreign: bool,
    is_in_cdata: bool,
    /// The second character of a reference, which goes in the next token.
    pending: Option<char>,
    /// What was read and is not known yet to be a tag or text.
    buffer: Vec<u8>,
    /// Which byte of the buffer goes in the next token, when it was text.
    emitted: Option<usize>,
    /// The name of the tag that hides or shows a script in a comment.
    script_tag: Vec<u8>,
    token_at: usize,
    token_start: Position,
    tag: TagState,
    doctype: Doctype,
}

fn push(buffer: &mut Vec<u8>, character: char) {
    buffer.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
}

impl<'a> Lexer<'a> {
    pub fn new(input: Input<'a>) -> Self {
        let token_start = input.position;
        Lexer {
            input,
            state: State::Data,
            reconsumes: false,
            is_in_foreign: false,
            is_in_cdata: false,
            pending: None,
            buffer: Vec::new(),
            emitted: None,
            script_tag: Vec::new(),
            token_at: 0,
            token_start,
            tag: TagState {
                buffer: Vec::new(),
                at: 0,
                start: Position::default(),
                tag: Tag::LAST,
                attributes: Vec::new(),
                drops_next_value: false,
                last_start: Tag::LAST,
                is_start: false,
                is_self_closing: false,
            },
            doctype: Doctype::default(),
        }
    }

    pub fn set_state(&mut self, state: State) {
        self.state = state;
    }

    /// The next token, and whether nothing is wrong in it.
    pub fn next_token(&mut self) -> (Token, bool) {
        if let Some(character) = self.pending.take() {
            self.reconsumes = true;
            let token = self.character(Some(character));
            self.reconsumes = false;
            return (token, true);
        }
        if let Some(token) = self.take_from_buffer() {
            return (token, true);
        }
        loop {
            let step = self.step(self.input.current);
            let advances = !std::mem::take(&mut self.reconsumes);
            match step {
                Step::Emit(token) => return (token, true),
                Step::EmitWrong(token) => return (token, false),
                Step::Next if advances => self.input.next(),
                Step::Next => {}
            }
        }
    }

    // Tokens.

    /// Makes a token of what was read since the last one.
    fn finish(&mut self, kind: Kind) -> Token {
        if !self.reconsumes {
            self.input.next();
        }
        let (position, at) = (self.token_start, self.token_at);
        self.begin_token();
        Token { kind, position, original: self.piece_from(at), is_injected: false }
    }

    fn begin_token(&mut self) {
        (self.token_at, self.token_start) = (self.input.at, self.input.position);
    }

    /// The page from here to the current character. A carriage return at the
    /// end belongs to the line break that comes after it.
    fn piece_from(&self, at: usize) -> Piece {
        let mut length = self.input.at.saturating_sub(at);
        if length > 0 && self.input.bytes[at + length - 1] == b'\r' {
            length -= 1;
        }
        Piece { at: Some(at), length }
    }

    fn character(&mut self, character: Option<char>) -> Token {
        let kind = match character {
            None => Kind::Eof,
            Some('\0') => Kind::Null,
            Some(character) if self.is_in_cdata => Kind::CData(character),
            Some(character @ ('\t' | '\n' | '\r' | '\x0c' | ' ')) => Kind::Space(character),
            Some(character) => Kind::Character(character),
        };
        self.finish(kind)
    }

    fn emit_current(&mut self) -> Step {
        Step::Emit(self.character(self.input.current))
    }

    /// What the states of a text do with a character that is not special.
    fn emit_text(&mut self, character: Option<char>) -> Step {
        if character == Some('\0') {
            self.input.error(ErrorKind::Utf8Null);
            return Step::EmitWrong(self.character(Some(REPLACEMENT)));
        }
        self.emit_current()
    }

    fn emit_doctype(&mut self) -> Token {
        let doctype = std::mem::take(&mut self.doctype);
        self.finish(Kind::Doctype(doctype))
    }

    fn emit_comment(&mut self) -> Token {
        let comment = self.take_buffer();
        self.finish(Kind::Comment(comment))
    }

    fn emit_tag(&mut self) -> Step {
        let attributes = std::mem::take(&mut self.tag.attributes);
        let tag = self.tag.tag;
        let kind = if self.tag.is_start {
            self.tag.last_start = tag;
            Kind::Start(StartTag { tag, attributes, is_self_closing: self.tag.is_self_closing })
        } else {
            Kind::End(tag)
        };
        Step::Emit(self.finish(kind))
    }

    fn emit_reference(&mut self) -> Step {
        let reference = reference::read(&mut self.input, ' ', false);
        let token = match reference.characters {
            Some((first, second)) => {
                // The input is already at what comes after it.
                self.reconsumes = true;
                self.pending = second;
                self.character(Some(first))
            }
            None => self.character(Some('&')),
        };
        if reference.is_correct { Step::Emit(token) } else { Step::EmitWrong(token) }
    }

    // The buffer of what may be a tag or text.

    fn clear_buffer(&mut self) {
        self.input.mark();
        self.buffer.clear();
        self.script_tag.clear();
    }

    fn take_buffer(&mut self) -> Vec<u8> {
        let text = std::mem::take(&mut self.buffer);
        self.clear_buffer();
        text
    }

    /// The buffer was text: goes back to where it begins and gives the first
    /// character of it.
    fn emit_buffer(&mut self) -> Token {
        self.input.reset();
        self.emitted = Some(0);
        self.take_from_buffer().unwrap_or_else(|| self.character(self.input.current))
    }

    fn take_from_buffer(&mut self) -> Option<Token> {
        let index = self.emitted.take()?;
        let &byte = self.buffer.get(index)?;
        // These characters are read again, but the one after them may have to
        // wait for the next state.
        let reconsumes = std::mem::take(&mut self.reconsumes);
        let token = self.character(Some(byte.into()));
        self.reconsumes = reconsumes;
        self.emitted = Some(index + 1);
        Some(token)
    }

    // The tag.

    fn begin_tag_text(&mut self) {
        self.tag.buffer.clear();
        (self.tag.at, self.tag.start) = (self.input.at, self.input.position);
    }

    fn begin_tag(&mut self, first: char, is_start: bool) {
        self.begin_tag_text();
        push(&mut self.tag.buffer, first.to_ascii_lowercase());
        self.tag.attributes.clear();
        self.tag.drops_next_value = false;
        self.tag.is_start = is_start;
        self.tag.is_self_closing = false;
    }

    fn abandon_tag(&mut self) {
        self.tag.attributes.clear();
        self.tag.buffer.clear();
    }

    /// Adds to what is read of the tag. The place where it begins is the one of
    /// the first character, unless there is a quote before it.
    fn push_tag(&mut self, character: char, moves_start: bool) {
        if self.tag.buffer.is_empty() && moves_start {
            self.begin_tag_text();
        }
        push(&mut self.tag.buffer, character);
    }

    fn finish_tag_name(&mut self) {
        self.tag.tag = Tag::from_name(&self.tag.buffer);
        self.begin_tag_text();
    }

    fn finish_attribute_name(&mut self) {
        self.tag.drops_next_value = false;
        if self.tag.attributes.iter().any(|attribute| attribute.name == self.tag.buffer) {
            let has_room = self.input.errors.add(
                ErrorKind::DuplicateAttribute,
                self.tag.start,
                Some(self.tag.at),
            );
            // Without room for the error the library in C kept what was read,
            // and the name of the next attribute began with it.
            if has_room {
                self.begin_tag_text();
            }
            self.tag.drops_next_value = true;
            return;
        }
        // While there is no value the attribute tells the name again.
        let original = self.piece_from(self.tag.at);
        let attribute = Attribute {
            namespace: AttributeNamespace::None,
            name: std::mem::take(&mut self.tag.buffer),
            original_name: original,
            value: Vec::new(),
            original_value: original,
            name_start: self.tag.start,
            name_end: self.input.position,
            value_start: Position::default(),
            value_end: Position::default(),
        };
        self.tag.attributes.push(attribute);
        self.begin_tag_text();
    }

    fn finish_attribute_value(&mut self) {
        let original_value = self.piece_from(self.tag.at);
        if std::mem::take(&mut self.tag.drops_next_value) {
            self.begin_tag_text();
            return;
        }
        if let Some(attribute) = self.tag.attributes.last_mut() {
            attribute.value = std::mem::take(&mut self.tag.buffer);
            attribute.original_value = original_value;
            attribute.value_start = self.tag.start;
            attribute.value_end = self.input.position;
        }
        self.begin_tag_text();
    }

    /// Whether the end tag that was read is the one of the last tag opened.
    fn is_appropriate_end(&self) -> bool {
        self.tag.last_start != Tag::LAST && self.tag.last_start == Tag::from_name(&self.tag.buffer)
    }

    // The states.

    /// Goes to a state.
    fn to(&mut self, state: State) -> Step {
        self.state = state;
        Step::Next
    }

    /// Goes to a state that will read the current character again.
    fn again(&mut self, state: State) -> Step {
        self.reconsumes = true;
        self.to(state)
    }

    fn wrong(&mut self, kind: ErrorKind, state: State) -> Step {
        self.input.error(kind);
        self.to(state)
    }

    fn step(&mut self, current: Option<char>) -> Step {
        match self.state {
            State::Data => self.data(current),
            State::RcData | State::RawText | State::Script | State::PlainText => self.text(current),
            State::ReferenceInData => {
                self.state = State::Data;
                self.emit_reference()
            }
            State::ReferenceInRcData => {
                self.state = State::RcData;
                self.emit_reference()
            }
            State::TagOpen => self.tag_open(current),
            State::EndTagOpen => self.end_tag_open(current),
            State::TagName => self.tag_name(current),
            State::TextLt(kind) => self.text_lt(current, kind),
            State::TextEndTagOpen(kind) => self.text_end_tag_open(current, kind),
            State::TextEndTagName(kind) => self.text_end_tag_name(current, kind),
            State::ScriptEscapedStart
            | State::ScriptEscapedStartDash
            | State::ScriptEscaped
            | State::ScriptEscapedDash
            | State::ScriptEscapedDashDash
            | State::ScriptEscapedLt
            | State::ScriptDoubleEscapedStart => self.escaped_script(current),
            State::ScriptDoubleEscaped
            | State::ScriptDoubleEscapedDash
            | State::ScriptDoubleEscapedDashDash
            | State::ScriptDoubleEscapedLt
            | State::ScriptDoubleEscapedEnd => self.double_escaped_script(current),
            State::BeforeAttributeName => self.before_attribute_name(current),
            State::AttributeName => self.attribute_name(current),
            State::AfterAttributeName => self.after_attribute_name(current),
            State::BeforeAttributeValue => self.before_attribute_value(current),
            State::AttributeValue(Quote::Unquoted) => self.attribute_value_unquoted(current),
            State::AttributeValue(quote) => self.attribute_value_quoted(current, quote),
            State::ReferenceInAttributeValue(quote) => self.reference_in_attribute_value(quote),
            State::AfterAttributeValueQuoted => self.after_attribute_value_quoted(current),
            State::SelfClosingStartTag => match current {
                Some('>') => {
                    self.state = State::Data;
                    self.tag.is_self_closing = true;
                    self.emit_tag()
                }
                None => {
                    self.abandon_tag();
                    self.wrong(ErrorKind::SolidusEof, State::Data)
                }
                Some(_) => {
                    self.input.error(ErrorKind::SolidusInvalid);
                    self.again(State::BeforeAttributeName)
                }
            },
            State::BogusComment => {
                while let Some(character) = self.input.current.filter(|&character| character != '>')
                {
                    push(&mut self.buffer, if character == '\0' { REPLACEMENT } else { character });
                    self.input.next();
                }
                self.state = State::Data;
                Step::Emit(self.emit_comment())
            }
            State::MarkupDeclaration => self.markup_declaration(),
            State::CommentStart
            | State::CommentStartDash
            | State::Comment
            | State::CommentEndDash
            | State::CommentEnd
            | State::CommentEndBang => self.comment(current),
            State::Doctype
            | State::BeforeDoctypeName
            | State::DoctypeName
            | State::AfterDoctypeName => self.doctype(current),
            State::AfterDoctypeKeyword(which) => self.after_doctype_keyword(current, which),
            State::BeforeDoctypeIdentifier(which) => self.before_doctype_identifier(current, which),
            State::DoctypeIdentifier(which, quote) => {
                self.doctype_identifier(current, which, quote)
            }
            State::AfterDoctypePublic
            | State::BetweenDoctypePublicAndSystem
            | State::AfterDoctypeSystem => self.after_doctype_identifier(current),
            State::BogusDoctype => match current {
                Some('>') | None => {
                    self.state = State::Data;
                    Step::EmitWrong(self.emit_doctype())
                }
                Some(_) => Step::Next,
            },
            State::CData => {
                if current.is_none() || self.input.consume(b"]]>", true) {
                    self.begin_token();
                    self.is_in_cdata = false;
                    self.again(State::Data)
                } else {
                    self.emit_current()
                }
            }
        }
    }

    fn data(&mut self, current: Option<char>) -> Step {
        match current {
            Some('&') => self.again(State::ReferenceInData),
            Some('<') => {
                self.clear_buffer();
                self.buffer.push(b'<');
                self.to(State::TagOpen)
            }
            Some('\0') => {
                self.input.error(ErrorKind::Utf8Null);
                Step::EmitWrong(self.character(current))
            }
            _ => self.emit_current(),
        }
    }

    fn text(&mut self, current: Option<char>) -> Step {
        let kind = match self.state {
            State::RcData => TextKind::RcData,
            State::RawText => TextKind::RawText,
            State::Script => TextKind::Script,
            _ => return self.emit_text(current),
        };
        match current {
            Some('&') if kind == TextKind::RcData => self.again(State::ReferenceInRcData),
            Some('<') => {
                self.clear_buffer();
                self.buffer.push(b'<');
                self.to(State::TextLt(kind))
            }
            _ => self.emit_text(current),
        }
    }

    fn tag_open(&mut self, current: Option<char>) -> Step {
        match current {
            Some('!') => {
                self.clear_buffer();
                self.to(State::MarkupDeclaration)
            }
            Some('/') => {
                self.buffer.push(b'/');
                self.to(State::EndTagOpen)
            }
            Some('?') => {
                self.clear_buffer();
                self.buffer.push(b'?');
                self.wrong(ErrorKind::TagStartsWithQuestion, State::BogusComment)
            }
            Some(letter) if letter.is_ascii_alphabetic() => {
                self.begin_tag(letter, true);
                self.to(State::TagName)
            }
            _ => {
                self.input.error(ErrorKind::TagInvalid);
                self.state = State::Data;
                Step::EmitWrong(self.emit_buffer())
            }
        }
    }

    fn end_tag_open(&mut self, current: Option<char>) -> Step {
        match current {
            Some('>') => self.wrong(ErrorKind::CloseTagEmpty, State::Data),
            None => {
                self.input.error(ErrorKind::CloseTagEof);
                self.state = State::Data;
                Step::Emit(self.emit_buffer())
            }
            Some(letter) if letter.is_ascii_alphabetic() => {
                self.begin_tag(letter, false);
                self.to(State::TagName)
            }
            Some(character) => {
                self.input.error(ErrorKind::CloseTagInvalid);
                self.clear_buffer();
                push(&mut self.buffer, character);
                self.to(State::BogusComment)
            }
        }
    }

    /// What comes after the name of a tag, if this ends the name.
    fn after_tag_name(&mut self, current: Option<char>) -> Option<Step> {
        let step = match current? {
            '\t' | '\n' | '\x0c' | ' ' => {
                self.finish_tag_name();
                self.to(State::BeforeAttributeName)
            }
            '/' => {
                self.finish_tag_name();
                self.to(State::SelfClosingStartTag)
            }
            '>' => {
                self.finish_tag_name();
                self.state = State::Data;
                self.emit_tag()
            }
            _ => return None,
        };
        Some(step)
    }

    fn tag_name(&mut self, current: Option<char>) -> Step {
        if let Some(step) = self.after_tag_name(current) {
            return step;
        }
        match current {
            None => {
                self.input.error(ErrorKind::TagEof);
                self.abandon_tag();
                self.to(State::Data)
            }
            Some('\0') => {
                self.input.error(ErrorKind::Utf8Null);
                self.push_tag(REPLACEMENT, true);
                Step::Next
            }
            // XML does not allow quotes in the name of a tag.
            Some('"' | '\'') => {
                self.input.error(ErrorKind::TagInvalid);
                self.push_tag('_', false);
                Step::Next
            }
            Some(character) => {
                self.push_tag(character.to_ascii_lowercase(), true);
                Step::Next
            }
        }
    }

    fn text_lt(&mut self, current: Option<char>, kind: TextKind) -> Step {
        match current {
            Some('/') => {
                self.buffer.push(b'/');
                self.to(State::TextEndTagOpen(kind))
            }
            Some('!') if kind == TextKind::Script => {
                self.state = State::ScriptEscapedStart;
                self.buffer.push(b'!');
                Step::Emit(self.emit_buffer())
            }
            _ => {
                self.state = kind.state();
                self.reconsumes = true;
                Step::Emit(self.emit_buffer())
            }
        }
    }

    fn text_end_tag_open(&mut self, current: Option<char>, kind: TextKind) -> Step {
        match current {
            Some(letter) if letter.is_ascii_alphabetic() => {
                self.begin_tag(letter, false);
                push(&mut self.buffer, letter);
                self.to(State::TextEndTagName(kind))
            }
            _ => {
                self.state = kind.state();
                Step::Emit(self.emit_buffer())
            }
        }
    }

    fn text_end_tag_name(&mut self, current: Option<char>, kind: TextKind) -> Step {
        if let Some(letter) = current.filter(char::is_ascii_alphabetic) {
            self.push_tag(letter.to_ascii_lowercase(), true);
            push(&mut self.buffer, letter);
            return Step::Next;
        }
        if self.is_appropriate_end()
            && let Some(step) = self.after_tag_name(current)
        {
            return step;
        }
        self.state = kind.state();
        self.abandon_tag();
        Step::Emit(self.emit_buffer())
    }

    fn emit_and_go(&mut self, state: State) -> Step {
        self.state = state;
        self.emit_current()
    }

    fn end_in_script(&mut self) -> Step {
        self.wrong(ErrorKind::ScriptEof, State::Data)
    }

    /// Whether this ends the name of a tag in a script that is in a comment.
    fn ends_script_tag(current: Option<char>) -> bool {
        matches!(current, Some('\t' | '\n' | '\x0c' | ' ' | '/' | '>'))
    }

    fn escaped_script(&mut self, current: Option<char>) -> Step {
        match (self.state, current) {
            (State::ScriptEscapedStart, Some('-')) => {
                self.emit_and_go(State::ScriptEscapedStartDash)
            }
            (State::ScriptEscapedStartDash, Some('-')) => {
                self.emit_and_go(State::ScriptEscapedDashDash)
            }
            (State::ScriptEscapedStart | State::ScriptEscapedStartDash, _) => {
                self.again(State::Script)
            }
            (State::ScriptEscapedLt, Some('/')) => {
                self.buffer.push(b'/');
                self.to(State::TextEndTagOpen(TextKind::ScriptEscaped))
            }
            (State::ScriptEscapedLt, Some(letter)) if letter.is_ascii_alphabetic() => {
                self.state = State::ScriptDoubleEscapedStart;
                push(&mut self.buffer, letter);
                push(&mut self.script_tag, letter.to_ascii_lowercase());
                Step::Emit(self.emit_buffer())
            }
            (State::ScriptEscapedLt, _) => {
                self.state = State::ScriptEscaped;
                Step::Emit(self.emit_buffer())
            }
            (State::ScriptDoubleEscapedStart, _) if Self::ends_script_tag(current) => {
                let is_script = self.script_tag == b"script";
                self.emit_and_go(if is_script {
                    State::ScriptDoubleEscaped
                } else {
                    State::ScriptEscaped
                })
            }
            (State::ScriptDoubleEscapedStart, Some(letter)) if letter.is_ascii_alphabetic() => {
                push(&mut self.script_tag, letter.to_ascii_lowercase());
                self.emit_current()
            }
            (State::ScriptDoubleEscapedStart, _) => self.again(State::ScriptEscaped),
            (State::ScriptEscaped, Some('-')) => self.emit_and_go(State::ScriptEscapedDash),
            (_, Some('-')) => self.emit_and_go(State::ScriptEscapedDashDash),
            (_, Some('<')) => {
                self.clear_buffer();
                self.buffer.push(b'<');
                self.to(State::ScriptEscapedLt)
            }
            (State::ScriptEscaped, None) => {
                self.input.error(ErrorKind::ScriptEof);
                self.emit_current()
            }
            (_, None) => self.end_in_script(),
            (State::ScriptEscapedDashDash, Some('>')) => self.emit_and_go(State::Script),
            (_, Some(_)) => {
                self.state = State::ScriptEscaped;
                self.emit_text(current)
            }
        }
    }

    fn double_escaped_script(&mut self, current: Option<char>) -> Step {
        match (self.state, current) {
            (State::ScriptDoubleEscapedLt, Some('/')) => {
                self.script_tag.clear();
                self.emit_and_go(State::ScriptDoubleEscapedEnd)
            }
            (State::ScriptDoubleEscapedLt, _) => self.again(State::ScriptDoubleEscaped),
            (State::ScriptDoubleEscapedEnd, _) if Self::ends_script_tag(current) => {
                let is_script = self.script_tag == b"script";
                self.emit_and_go(if is_script {
                    State::ScriptEscaped
                } else {
                    State::ScriptDoubleEscaped
                })
            }
            (State::ScriptDoubleEscapedEnd, Some(letter)) if letter.is_ascii_alphabetic() => {
                push(&mut self.script_tag, letter.to_ascii_lowercase());
                self.emit_current()
            }
            (State::ScriptDoubleEscapedEnd, _) => self.again(State::ScriptDoubleEscaped),
            (State::ScriptDoubleEscaped, Some('-')) => {
                self.emit_and_go(State::ScriptDoubleEscapedDash)
            }
            (_, Some('-')) => self.emit_and_go(State::ScriptDoubleEscapedDashDash),
            (_, Some('<')) => self.emit_and_go(State::ScriptDoubleEscapedLt),
            (_, None) => self.end_in_script(),
            (State::ScriptDoubleEscapedDashDash, Some('>')) => self.emit_and_go(State::Script),
            (_, Some(_)) => {
                self.state = State::ScriptDoubleEscaped;
                self.emit_text(current)
            }
        }
    }

    // Attributes.

    fn before_attribute_name(&mut self, current: Option<char>) -> Step {
        match current {
            Some('\t' | '\n' | '\x0c' | ' ') => Step::Next,
            Some('=') => {
                self.input.error(ErrorKind::AttributeNameInvalid);
                self.push_tag('=', true);
                self.to(State::AttributeName)
            }
            _ => self.new_attribute_name(current),
        }
    }

    fn after_attribute_name(&mut self, current: Option<char>) -> Step {
        match current {
            Some('\t' | '\n' | '\x0c' | ' ') => Step::Next,
            Some('=') => self.to(State::BeforeAttributeValue),
            _ => self.new_attribute_name(current),
        }
    }

    /// A character with which an attribute can begin, or the tag end.
    fn new_attribute_name(&mut self, current: Option<char>) -> Step {
        match current {
            Some('/') => self.to(State::SelfClosingStartTag),
            Some('>') => {
                self.state = State::Data;
                self.emit_tag()
            }
            // The library in C lost this character, which goes in the name in
            // the standard.
            Some('\0') => self.wrong(ErrorKind::Utf8Null, State::AttributeName),
            None => {
                self.input.error(ErrorKind::AttributeNameEof);
                self.abandon_tag();
                self.to(State::Data)
            }
            Some(character) => {
                if matches!(character, '"' | '\'' | '<') {
                    self.input.error(ErrorKind::AttributeNameInvalid);
                }
                self.push_tag(character.to_ascii_lowercase(), true);
                self.to(State::AttributeName)
            }
        }
    }

    fn attribute_name(&mut self, current: Option<char>) -> Step {
        match current {
            Some('\t' | '\n' | '\x0c' | ' ') => {
                self.finish_attribute_name();
                self.to(State::AfterAttributeName)
            }
            Some('/') => {
                self.finish_attribute_name();
                self.to(State::SelfClosingStartTag)
            }
            Some('=') => {
                self.finish_attribute_name();
                self.to(State::BeforeAttributeValue)
            }
            Some('>') => {
                self.finish_attribute_name();
                self.state = State::Data;
                self.emit_tag()
            }
            Some('\0') => {
                self.input.error(ErrorKind::Utf8Null);
                self.push_tag(REPLACEMENT, true);
                Step::Next
            }
            None => {
                self.abandon_tag();
                self.wrong(ErrorKind::AttributeNameEof, State::Data)
            }
            Some(character) => {
                if matches!(character, '"' | '\'' | '<') {
                    self.input.error(ErrorKind::AttributeNameInvalid);
                }
                self.push_tag(character.to_ascii_lowercase(), true);
                Step::Next
            }
        }
    }

    fn before_attribute_value(&mut self, current: Option<char>) -> Step {
        match current {
            Some('\t' | '\n' | '\x0c' | ' ') => Step::Next,
            Some(quote @ ('"' | '\'')) => {
                (self.tag.at, self.tag.start) = (self.input.at, self.input.position);
                self.to(State::AttributeValue(if quote == '"' {
                    Quote::Double
                } else {
                    Quote::Single
                }))
            }
            Some('&') => self.again(State::AttributeValue(Quote::Unquoted)),
            Some('\0') => {
                self.input.error(ErrorKind::Utf8Null);
                self.push_tag(REPLACEMENT, true);
                self.to(State::AttributeValue(Quote::Unquoted))
            }
            None => self.end_in_attribute(ErrorKind::AttributeUnquotedEof),
            Some('>') => {
                self.input.error(ErrorKind::AttributeUnquotedRightBracket);
                self.state = State::Data;
                match self.emit_tag() {
                    Step::Emit(token) => Step::EmitWrong(token),
                    step => step,
                }
            }
            Some(character) => {
                if matches!(character, '<' | '=' | '`') {
                    self.input.error(ErrorKind::AttributeUnquotedEquals);
                }
                self.push_tag(character, true);
                self.to(State::AttributeValue(Quote::Unquoted))
            }
        }
    }

    fn end_in_attribute(&mut self, kind: ErrorKind) -> Step {
        self.input.error(kind);
        self.abandon_tag();
        self.again(State::Data)
    }

    fn attribute_value_quoted(&mut self, current: Option<char>, quote: Quote) -> Step {
        let (end, eof) = match quote {
            Quote::Single => ('\'', ErrorKind::AttributeSingleQuoteEof),
            _ => ('"', ErrorKind::AttributeDoubleQuoteEof),
        };
        match current {
            Some('&') => self.again(State::ReferenceInAttributeValue(quote)),
            Some('\0') => {
                self.input.error(ErrorKind::Utf8Null);
                self.push_tag(REPLACEMENT, false);
                Step::Next
            }
            None => self.end_in_attribute(eof),
            Some(character) if character == end => self.to(State::AfterAttributeValueQuoted),
            Some(character) => {
                self.push_tag(character, false);
                Step::Next
            }
        }
    }

    fn attribute_value_unquoted(&mut self, current: Option<char>) -> Step {
        match current {
            Some('\t' | '\n' | '\x0c' | ' ') => {
                self.finish_attribute_value();
                self.to(State::BeforeAttributeName)
            }
            Some('&') => self.again(State::ReferenceInAttributeValue(Quote::Unquoted)),
            Some('>') => {
                self.finish_attribute_value();
                self.state = State::Data;
                self.emit_tag()
            }
            Some('\0') => {
                self.input.error(ErrorKind::Utf8Null);
                self.push_tag(REPLACEMENT, true);
                Step::Next
            }
            None => self.end_in_attribute(ErrorKind::AttributeUnquotedEof),
            Some(character) => {
                if matches!(character, '<' | '=' | '"' | '\'' | '`') {
                    self.input.error(ErrorKind::AttributeUnquotedEquals);
                }
                self.push_tag(character, true);
                Step::Next
            }
        }
    }

    fn reference_in_attribute_value(&mut self, quote: Quote) -> Step {
        let (end, is_unquoted) = match quote {
            Quote::Double => ('"', false),
            Quote::Single => ('\'', false),
            Quote::Unquoted => ('>', true),
        };
        match reference::read(&mut self.input, end, true).characters {
            Some((first, second)) => {
                self.reconsumes = true;
                self.push_tag(first, is_unquoted);
                if let Some(second) = second {
                    self.push_tag(second, is_unquoted);
                }
            }
            None => self.push_tag('&', is_unquoted),
        }
        self.to(State::AttributeValue(quote))
    }

    fn after_attribute_value_quoted(&mut self, current: Option<char>) -> Step {
        self.finish_attribute_value();
        match current {
            Some('\t' | '\n' | '\x0c' | ' ') => self.to(State::BeforeAttributeName),
            Some('/') => self.to(State::SelfClosingStartTag),
            Some('>') => {
                self.state = State::Data;
                self.emit_tag()
            }
            None => self.end_in_attribute(ErrorKind::AttributeAfterEof),
            Some(_) => {
                self.input.error(ErrorKind::AttributeAfterInvalid);
                self.again(State::BeforeAttributeName)
            }
        }
    }

    // Comments.

    fn markup_declaration(&mut self) -> Step {
        if self.input.consume(b"--", true) {
            self.again(State::CommentStart)
        } else if self.input.consume(b"DOCTYPE", false) {
            self.again(State::Doctype)
        } else if self.is_in_foreign && self.input.consume(b"[CDATA[", true) {
            self.is_in_cdata = true;
            self.again(State::CData)
        } else {
            self.input.error(ErrorKind::DashesOrDoctype);
            self.clear_buffer();
            self.again(State::BogusComment)
        }
    }

    fn comment(&mut self, current: Option<char>) -> Step {
        // What was read and was not the end of the comment after all.
        let before: &[u8] = match self.state {
            State::CommentStart | State::Comment => b"",
            State::CommentStartDash | State::CommentEndDash => b"-",
            State::CommentEnd => b"--",
            _ => b"--!",
        };
        match (self.state, current) {
            (State::CommentStart, Some('-')) => self.to(State::CommentStartDash),
            (State::Comment, Some('-')) => self.to(State::CommentEndDash),
            (State::CommentStartDash | State::CommentEndDash, Some('-')) => {
                self.to(State::CommentEnd)
            }
            (State::CommentEnd, Some('-')) => {
                self.input.error(ErrorKind::CommentDashAfterDoubleDash);
                self.buffer.push(b'-');
                Step::Next
            }
            (_, Some('-')) => {
                self.buffer.extend_from_slice(before);
                self.to(State::CommentEndDash)
            }
            (State::CommentStart | State::CommentStartDash, Some('>')) => {
                self.input.error(ErrorKind::CommentInvalid);
                self.state = State::Data;
                Step::EmitWrong(self.emit_comment())
            }
            (State::CommentEnd | State::CommentEndBang, Some('>')) => {
                self.state = State::Data;
                Step::Emit(self.emit_comment())
            }
            (State::CommentEnd, Some('!')) => {
                self.wrong(ErrorKind::CommentBangAfterDoubleDash, State::CommentEndBang)
            }
            (_, Some('\0')) => {
                self.input.error(ErrorKind::Utf8Null);
                self.buffer.extend_from_slice(before);
                push(&mut self.buffer, REPLACEMENT);
                self.to(State::Comment)
            }
            (state, None) => {
                self.input.error(match state {
                    State::CommentEnd => ErrorKind::Utf8Null,
                    State::CommentEndBang => ErrorKind::CommentEndBangEof,
                    _ => ErrorKind::CommentEof,
                });
                self.state = State::Data;
                Step::EmitWrong(self.emit_comment())
            }
            (state, Some(character)) => {
                if state == State::CommentEnd {
                    self.input.error(ErrorKind::CommentInvalid);
                }
                self.buffer.extend_from_slice(before);
                push(&mut self.buffer, character);
                self.to(State::Comment)
            }
        }
    }

    // The document type.

    /// A document type that ends where it should not.
    fn broken_doctype(&mut self, kind: ErrorKind, state: State) -> Step {
        self.input.error(kind);
        self.state = state;
        self.doctype.forces_quirks = true;
        Step::EmitWrong(self.emit_doctype())
    }

    fn doctype(&mut self, current: Option<char>) -> Step {
        match (self.state, current) {
            (State::Doctype, Some('\t' | '\n' | '\x0c' | ' ')) => self.to(State::BeforeDoctypeName),
            (State::Doctype | State::BeforeDoctypeName | State::AfterDoctypeName, None) => {
                self.broken_doctype(ErrorKind::DoctypeEof, State::Data)
            }
            (State::Doctype, Some(_)) => {
                self.input.error(ErrorKind::DoctypeSpace);
                self.doctype.forces_quirks = true;
                self.again(State::BeforeDoctypeName)
            }
            (State::DoctypeName, Some('\t' | '\n' | '\x0c' | ' ')) => {
                self.doctype.name = self.take_buffer();
                self.to(State::AfterDoctypeName)
            }
            (_, Some('\t' | '\n' | '\x0c' | ' ')) => Step::Next,
            (State::BeforeDoctypeName, Some('>')) => {
                self.broken_doctype(ErrorKind::DoctypeRightBracket, State::Data)
            }
            (state, Some('>')) => {
                if state == State::DoctypeName {
                    self.doctype.name = self.take_buffer();
                }
                self.state = State::Data;
                Step::Emit(self.emit_doctype())
            }
            (State::AfterDoctypeName, Some(_)) => {
                if self.input.consume(b"PUBLIC", false) {
                    self.again(State::AfterDoctypeKeyword(Identifier::Public))
                } else if self.input.consume(b"SYSTEM", false) {
                    self.again(State::AfterDoctypeKeyword(Identifier::System))
                } else {
                    self.doctype.forces_quirks = true;
                    self.wrong(ErrorKind::DoctypeSpaceOrRightBracket, State::BogusDoctype)
                }
            }
            (_, None) => {
                self.doctype.name = self.take_buffer();
                self.broken_doctype(ErrorKind::DoctypeEof, State::Data)
            }
            (state, Some('\0')) => {
                if state == State::BeforeDoctypeName {
                    self.doctype.forces_quirks = true;
                }
                push(&mut self.buffer, REPLACEMENT);
                self.wrong(ErrorKind::Utf8Null, State::DoctypeName)
            }
            (_, Some(character)) => {
                self.doctype.forces_quirks = false;
                push(&mut self.buffer, character.to_ascii_lowercase());
                self.to(State::DoctypeName)
            }
        }
    }

    fn after_doctype_keyword(&mut self, current: Option<char>, which: Identifier) -> Step {
        match current {
            Some('\t' | '\n' | '\x0c' | ' ') => self.to(State::BeforeDoctypeIdentifier(which)),
            Some(quote @ ('"' | '\'')) => {
                self.wrong(ErrorKind::DoctypeInvalid, State::DoctypeIdentifier(which, quote))
            }
            Some('>') if which == Identifier::Public => {
                self.broken_doctype(ErrorKind::DoctypeRightBracket, State::Data)
            }
            _ => self.without_identifier(current, which),
        }
    }

    fn before_doctype_identifier(&mut self, current: Option<char>, which: Identifier) -> Step {
        match current {
            Some('\t' | '\n' | '\x0c' | ' ') => Step::Next,
            Some(quote @ ('"' | '\'')) => self.to(State::DoctypeIdentifier(which, quote)),
            _ => self.without_identifier(current, which),
        }
    }

    fn without_identifier(&mut self, current: Option<char>, which: Identifier) -> Step {
        match (current, which) {
            (Some('>'), _) => self.broken_doctype(ErrorKind::DoctypeEnd, State::Data),
            (None, _) => self.broken_doctype(ErrorKind::DoctypeEof, State::Data),
            (Some(_), Identifier::Public) => {
                self.broken_doctype(ErrorKind::DoctypeInvalid, State::BogusDoctype)
            }
            (Some(_), Identifier::System) => {
                self.doctype.forces_quirks = true;
                self.wrong(ErrorKind::DoctypeInvalid, State::BogusDoctype)
            }
        }
    }

    fn doctype_identifier(
        &mut self,
        current: Option<char>,
        which: Identifier,
        quote: char,
    ) -> Step {
        let end = match current {
            Some('\0') => {
                self.input.error(ErrorKind::Utf8Null);
                push(&mut self.buffer, REPLACEMENT);
                return Step::Next;
            }
            Some(character) if character == quote => None,
            Some('>') => Some(ErrorKind::DoctypeEnd),
            None if which == Identifier::System && quote == '\'' => Some(ErrorKind::DoctypeInvalid),
            None => Some(ErrorKind::DoctypeEof),
            Some(character) => {
                push(&mut self.buffer, character);
                return Step::Next;
            }
        };
        if let Some(kind) = end {
            self.input.error(kind);
        }
        let identifier = self.take_buffer();
        let after = match which {
            Identifier::Public => {
                (self.doctype.public, self.doctype.has_public) = (identifier, true);
                State::AfterDoctypePublic
            }
            Identifier::System => {
                (self.doctype.system, self.doctype.has_system) = (identifier, true);
                State::AfterDoctypeSystem
            }
        };
        if end.is_none() {
            return self.to(after);
        }
        self.state = State::Data;
        self.doctype.forces_quirks = true;
        Step::EmitWrong(self.emit_doctype())
    }

    fn after_doctype_identifier(&mut self, current: Option<char>) -> Step {
        match (self.state, current) {
            (State::AfterDoctypePublic, Some('\t' | '\n' | '\x0c' | ' ')) => {
                self.to(State::BetweenDoctypePublicAndSystem)
            }
            (_, Some('\t' | '\n' | '\x0c' | ' ')) => Step::Next,
            (_, Some('>')) => {
                self.state = State::Data;
                Step::Emit(self.emit_doctype())
            }
            (_, None) => self.broken_doctype(ErrorKind::DoctypeEof, State::Data),
            (State::AfterDoctypeSystem, Some(_)) => {
                self.wrong(ErrorKind::DoctypeInvalid, State::BogusDoctype)
            }
            (state, Some(quote @ ('"' | '\''))) => {
                if state == State::AfterDoctypePublic {
                    self.input.error(ErrorKind::DoctypeInvalid);
                }
                self.to(State::DoctypeIdentifier(Identifier::System, quote))
            }
            (State::AfterDoctypePublic, Some(_)) => {
                self.doctype.forces_quirks = true;
                self.wrong(ErrorKind::DoctypeInvalid, State::BogusDoctype)
            }
            (_, Some(_)) => self.broken_doctype(ErrorKind::DoctypeInvalid, State::BogusDoctype),
        }
    }
}
