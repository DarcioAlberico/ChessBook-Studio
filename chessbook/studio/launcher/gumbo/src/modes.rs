//! What each token does in each part of a page: the "insertion modes" of the
//! standard. Every function here tells whether nothing was wrong.

use std::mem;

use crate::abi::{Namespace, Quirks};
use crate::doctype;
use crate::lexer::{Kind, State};
use crate::parser::{
    DOCUMENT, Data, Id, Mode, Parser, attribute_is, flag, has_attribute, is_heading, name_in_tag,
};
use crate::tag::Tag;

/// What the token is, without what is inside it.
#[derive(Clone, Copy)]
enum Seen {
    Doctype,
    Start(Tag),
    End(Tag),
    Comment,
    Space,
    Character,
    CData,
    Null,
    Eof,
}

use Seen::{CData, Character, Comment, Doctype, End, Eof, Null, Space, Start};

/// Elements where, in XHTML, nothing has to be inside.
fn may_be_empty_in_xhtml(tag: Tag) -> bool {
    matches!(
        tag,
        Tag::IFRAME
            | Tag::NOEMBED
            | Tag::NOFRAMES
            | Tag::NOSCRIPT
            | Tag::SCRIPT
            | Tag::STYLE
            | Tag::TEXTAREA
            | Tag::TITLE
            | Tag::XMP
    )
}

/// Elements that may still be open when a page ends.
fn may_stay_open(tag: Tag) -> bool {
    matches!(
        tag,
        Tag::DD
            | Tag::DT
            | Tag::LI
            | Tag::P
            | Tag::TBODY
            | Tag::TD
            | Tag::TFOOT
            | Tag::TH
            | Tag::THEAD
            | Tag::TR
            | Tag::BODY
            | Tag::HTML
    )
}

/// Elements that may still be open when the body is closed.
fn may_stay_open_in_body(tag: Tag) -> bool {
    may_stay_open(tag)
        || matches!(tag, Tag::OPTGROUP | Tag::OPTION | Tag::RB | Tag::RP | Tag::RT | Tag::RTC)
}

/// Elements of HTML that end the SVG or MathML in which they are.
fn leaves_foreign(tag: Tag) -> bool {
    is_heading(tag)
        || matches!(
            tag,
            Tag::B
                | Tag::BIG
                | Tag::BLOCKQUOTE
                | Tag::BODY
                | Tag::BR
                | Tag::CENTER
                | Tag::CODE
                | Tag::DD
                | Tag::DIV
                | Tag::DL
                | Tag::DT
                | Tag::EM
                | Tag::EMBED
                | Tag::HEAD
                | Tag::HR
                | Tag::I
                | Tag::IMG
                | Tag::LI
                | Tag::LISTING
                | Tag::MENU
                | Tag::META
                | Tag::NOBR
                | Tag::OL
                | Tag::P
                | Tag::PRE
                | Tag::RUBY
                | Tag::S
                | Tag::SMALL
                | Tag::SPAN
                | Tag::STRONG
                | Tag::STRIKE
                | Tag::SUB
                | Tag::SUP
                | Tag::TABLE
                | Tag::TT
                | Tag::U
                | Tag::UL
                | Tag::VAR
        )
}

impl Parser<'_> {
    fn seen(&self) -> Seen {
        match &self.token.kind {
            Kind::Doctype(_) => Doctype,
            Kind::Start(start) => Start(start.tag),
            Kind::End(tag) => End(*tag),
            Kind::Comment(_) => Comment,
            Kind::Space(_) => Space,
            Kind::Character(_) => Character,
            Kind::CData(_) => CData,
            Kind::Null => Null,
            Kind::Eof => Eof,
        }
    }

    pub(crate) fn handle_html(&mut self) -> bool {
        match self.mode {
            Mode::Initial => self.initial(),
            Mode::BeforeHtml => self.before_html(),
            Mode::BeforeHead => self.before_head(),
            Mode::InHead => self.in_head(),
            Mode::InHeadNoscript => self.in_head_noscript(),
            Mode::AfterHead => self.after_head(),
            Mode::InBody => self.in_body(),
            Mode::Text => self.in_text(),
            Mode::InTable => self.in_table(),
            Mode::InTableText => self.in_table_text(),
            Mode::InCaption => self.in_caption(),
            Mode::InColumnGroup => self.in_column_group(),
            Mode::InTableBody => self.in_table_body(),
            Mode::InRow => self.in_row(),
            Mode::InCell => self.in_cell(),
            Mode::InSelect => self.in_select(),
            Mode::InSelectInTable => self.in_select_in_table(),
            Mode::InTemplate => self.in_template(),
            Mode::AfterBody => self.after_body(),
            Mode::InFrameset => self.in_frameset(),
            Mode::AfterFrameset => self.after_frameset(),
            Mode::AfterAfterBody => self.after_after_body(),
            Mode::AfterAfterFrameset => self.after_after_frameset(),
        }
    }

    fn acknowledge(&mut self) {
        self.is_self_closing_acknowledged = true;
    }

    fn insert_text(&mut self) -> bool {
        self.insert_character();
        true
    }

    /// Makes an element of the token that is never closed.
    fn insert_alone(&mut self) -> bool {
        self.insert_void();
        self.acknowledge();
        true
    }

    fn insert_and_go(&mut self, mode: Mode) -> bool {
        self.insert_from_token();
        self.mode = mode;
        true
    }

    fn go(&mut self, mode: Mode) -> bool {
        self.reprocess_in(mode);
        true
    }

    // Before the body.

    fn initial(&mut self) -> bool {
        match self.seen() {
            Space => true,
            Comment => self.insert_comment(Some(DOCUMENT)),
            Doctype => {
                let Kind::Doctype(new) = &mut self.token.kind else {
                    return true;
                };
                let new = mem::take(new);
                let is_correct = doctype::is_correct(&new);
                self.nodes[DOCUMENT].data =
                    Data::Document { quirks: doctype::quirks(&new), doctype: Some(new) };
                self.mode = Mode::BeforeHtml;
                if !is_correct {
                    self.error();
                }
                is_correct
            }
            _ => {
                self.error();
                self.set_quirks(Quirks::Full);
                self.go(Mode::BeforeHtml)
            }
        }
    }

    fn before_html(&mut self) -> bool {
        match self.seen() {
            Doctype => return self.refuse(),
            Comment => return self.insert_comment(Some(DOCUMENT)),
            Space => return true,
            Start(Tag::HTML) => {
                self.root = Some(self.insert_from_token());
                self.mode = Mode::BeforeHead;
                return true;
            }
            End(Tag::HEAD | Tag::BODY | Tag::HTML | Tag::BR) => {}
            End(_) => return self.refuse(),
            _ => {}
        }
        self.root = Some(self.insert_implied(Tag::HTML, flag::IMPLIED));
        self.go(Mode::BeforeHead)
    }

    fn before_head(&mut self) -> bool {
        match self.seen() {
            Doctype => return self.refuse(),
            Comment => return self.insert_comment(None),
            Space => return true,
            Start(Tag::HEAD) => {
                self.head = Some(self.insert_from_token());
                self.mode = Mode::InHead;
                return true;
            }
            End(Tag::HEAD | Tag::BODY | Tag::HTML | Tag::BR) => {}
            End(_) => return self.refuse(),
            _ => {}
        }
        self.head = Some(self.insert_implied(Tag::HEAD, flag::IMPLIED));
        self.go(Mode::InHead)
    }

    fn in_head(&mut self) -> bool {
        match self.seen() {
            Space => return self.insert_text(),
            Doctype => return self.refuse(),
            Comment => return self.insert_comment(None),
            Start(tag) if may_be_empty_in_xhtml(tag) && self.closes_itself() => {
                self.insert_from_token();
                return true;
            }
            Start(Tag::HTML) => return self.in_body(),
            Start(Tag::BASE | Tag::BASEFONT | Tag::BGSOUND | Tag::LINK | Tag::META) => {
                return self.insert_alone();
            }
            Start(Tag::TITLE) => return self.insert_with_text(State::RcData),
            Start(Tag::NOFRAMES | Tag::STYLE) => return self.insert_with_text(State::RawText),
            Start(Tag::SCRIPT) => return self.insert_with_text(State::Script),
            Start(Tag::NOSCRIPT) => return self.insert_and_go(Mode::InHeadNoscript),
            Start(Tag::TEMPLATE) => {
                self.insert_and_go(Mode::InTemplate);
                self.formatting.push(None);
                self.allows_frameset = false;
                self.template_modes.push(Mode::InTemplate);
                return true;
            }
            Start(Tag::HEAD) => return self.refuse(),
            End(tag)
                if self.settings.uses_xhtml_rules
                    && self.token.is_injected
                    && may_be_empty_in_xhtml(tag) =>
            {
                self.pop();
                return true;
            }
            End(Tag::HEAD) => {
                self.pop();
                self.mode = Mode::AfterHead;
                return true;
            }
            End(Tag::BODY | Tag::HTML | Tag::BR) => {}
            End(Tag::TEMPLATE) if self.has_open(Tag::TEMPLATE) => {
                self.close_implied_thoroughly();
                let is_correct = self.here() == Some(Tag::TEMPLATE);
                if !is_correct {
                    self.error();
                }
                self.leave_template();
                return is_correct;
            }
            End(_) => return self.refuse(),
            _ => {}
        }
        self.pop();
        self.go(Mode::AfterHead)
    }

    fn leave_template(&mut self) {
        self.pop_through(|tag| tag == Tag::TEMPLATE);
        self.clear_formatting();
        self.template_modes.pop();
        self.reset_mode();
    }

    fn in_head_noscript(&mut self) -> bool {
        match self.seen() {
            Doctype => return self.refuse(),
            Space
            | Comment
            | Start(
                Tag::BASEFONT | Tag::BGSOUND | Tag::LINK | Tag::META | Tag::NOFRAMES | Tag::STYLE,
            ) => return self.in_head(),
            Start(Tag::HTML) => return self.in_body(),
            Start(Tag::HEAD | Tag::NOSCRIPT) => return self.refuse(),
            End(Tag::NOSCRIPT) => {
                self.pop();
                self.mode = Mode::InHead;
                return true;
            }
            End(Tag::BR) => {}
            End(_) => return self.refuse(),
            _ => {}
        }
        self.error();
        self.pop();
        self.reprocess_in(Mode::InHead);
        false
    }

    fn after_head(&mut self) -> bool {
        match self.seen() {
            Space => return self.insert_text(),
            Doctype => return self.refuse(),
            Comment => return self.insert_comment(None),
            Start(Tag::HTML) => return self.in_body(),
            Start(Tag::BODY) => {
                self.allows_frameset = false;
                return self.insert_and_go(Mode::InBody);
            }
            Start(Tag::FRAMESET) => return self.insert_and_go(Mode::InFrameset),
            Start(
                Tag::BASE
                | Tag::BASEFONT
                | Tag::BGSOUND
                | Tag::LINK
                | Tag::META
                | Tag::NOFRAMES
                | Tag::SCRIPT
                | Tag::STYLE
                | Tag::TEMPLATE
                | Tag::TITLE,
            ) => {
                self.error();
                // The text until here does not go in the head.
                self.flush_text();
                self.open.extend(self.head);
                let is_correct = self.in_head();
                if let Some(head) = self.head {
                    self.remove_open(head);
                }
                return is_correct;
            }
            Start(Tag::HEAD) => return self.refuse(),
            End(Tag::TEMPLATE) => return self.in_head(),
            End(Tag::BODY | Tag::HTML | Tag::BR) => {}
            End(_) => return self.refuse(),
            _ => {}
        }
        self.insert_implied(Tag::BODY, flag::IMPLIED);
        self.go(Mode::InBody)
    }

    // The body.

    fn in_body(&mut self) -> bool {
        match self.seen() {
            Null | Doctype => self.refuse(),
            Space => {
                self.reconstruct_formatting();
                self.insert_text()
            }
            Character | CData => {
                self.reconstruct_formatting();
                self.allows_frameset = false;
                self.insert_text()
            }
            Comment => self.insert_comment(None),
            Eof => {
                for index in 0..self.open.len() {
                    if !self.html_tag(self.open[index]).is_some_and(may_stay_open) {
                        self.error();
                    }
                }
                self.template_modes.is_empty() || self.in_template()
            }
            Start(tag) => self.start_in_body(tag),
            End(tag) => self.end_in_body(tag),
        }
    }

    /// The body of the page, if it is where it should be.
    fn body(&self) -> Option<Id> {
        self.open.get(1).copied().filter(|&id| self.html_tag(id) == Some(Tag::BODY))
    }

    /// Makes an element that ends the paragraph before it.
    fn insert_block(&mut self) -> bool {
        let is_correct = self.close_paragraph();
        self.insert_from_token();
        is_correct
    }

    fn insert_formatting(&mut self) {
        let id = self.insert_from_token();
        self.add_formatting(id);
    }

    fn start_in_body(&mut self, tag: Tag) -> bool {
        match tag {
            Tag::HTML => {
                self.error();
                match self.root.filter(|_| !self.has_open(Tag::TEMPLATE)) {
                    Some(root) => self.merge_attributes(root),
                    None => self.ignore(),
                }
                false
            }
            Tag::BASE
            | Tag::BASEFONT
            | Tag::BGSOUND
            | Tag::LINK
            | Tag::META
            | Tag::NOFRAMES
            | Tag::SCRIPT
            | Tag::STYLE
            | Tag::TEMPLATE
            | Tag::TITLE => self.in_head(),
            Tag::BODY => {
                self.error();
                match self.body().filter(|_| !self.has_open(Tag::TEMPLATE)) {
                    Some(body) => {
                        self.allows_frameset = false;
                        self.merge_attributes(body);
                    }
                    None => self.ignore(),
                }
                false
            }
            Tag::FRAMESET => {
                self.error();
                let Some(body) = self.body().filter(|_| self.allows_frameset) else {
                    self.ignore();
                    return false;
                };
                // The frames take the place of the body.
                while self.open.len() > 1 {
                    self.pop();
                }
                self.clear_formatting();
                self.remove_from_parent(body);
                self.insert_and_go(Mode::InFrameset)
            }
            Tag::ADDRESS
            | Tag::ARTICLE
            | Tag::ASIDE
            | Tag::BLOCKQUOTE
            | Tag::CENTER
            | Tag::DETAILS
            | Tag::DIALOG
            | Tag::DIR
            | Tag::DIV
            | Tag::DL
            | Tag::FIELDSET
            | Tag::FIGCAPTION
            | Tag::FIGURE
            | Tag::FOOTER
            | Tag::HEADER
            | Tag::HGROUP
            | Tag::MENU
            | Tag::MAIN
            | Tag::NAV
            | Tag::OL
            | Tag::P
            | Tag::SEARCH
            | Tag::SECTION
            | Tag::SUMMARY
            | Tag::UL => self.insert_block(),
            Tag::H1 | Tag::H2 | Tag::H3 | Tag::H4 | Tag::H5 | Tag::H6 => {
                let mut is_correct = self.close_paragraph();
                if self.here().is_some_and(is_heading) {
                    self.error();
                    self.pop();
                    is_correct = false;
                }
                self.insert_from_token();
                is_correct
            }
            Tag::PRE | Tag::LISTING => {
                let is_correct = self.insert_block();
                self.skips_line_feed = true;
                self.allows_frameset = false;
                is_correct
            }
            Tag::FORM => {
                let is_in_template = self.has_open(Tag::TEMPLATE);
                if self.form.is_some() && !is_in_template {
                    return self.refuse();
                }
                let is_correct = self.insert_block();
                if !is_in_template {
                    self.form = self.current();
                }
                is_correct
            }
            Tag::LI => {
                self.close_item(|tag| tag == Tag::LI);
                self.insert_block()
            }
            Tag::DD | Tag::DT => {
                self.close_item(|tag| matches!(tag, Tag::DD | Tag::DT));
                self.insert_block()
            }
            Tag::PLAINTEXT => {
                self.lexer.set_state(State::PlainText);
                self.insert_block()
            }
            Tag::BUTTON => {
                if self.is_in_scope(Tag::BUTTON) {
                    self.error();
                    self.close(Tag::BUTTON);
                    self.reprocesses = true;
                    return false;
                }
                self.reconstruct_formatting();
                self.insert_from_token();
                self.allows_frameset = false;
                true
            }
            Tag::A => {
                let is_correct = self.last_formatting(Tag::A).is_none();
                if !is_correct {
                    self.error();
                    self.adopt(Tag::A);
                    // It may still be there.
                    if let Some(index) = self.last_formatting(Tag::A)
                        && let Some(id) = self.formatting.remove(index)
                    {
                        self.remove_open(id);
                    }
                }
                self.reconstruct_formatting();
                self.insert_formatting();
                is_correct
            }
            Tag::B
            | Tag::BIG
            | Tag::CODE
            | Tag::EM
            | Tag::FONT
            | Tag::I
            | Tag::S
            | Tag::SMALL
            | Tag::STRIKE
            | Tag::STRONG
            | Tag::TT
            | Tag::U => {
                self.reconstruct_formatting();
                self.insert_formatting();
                true
            }
            Tag::NOBR => {
                self.reconstruct_formatting();
                let is_correct = !self.is_in_scope(Tag::NOBR);
                if !is_correct {
                    self.error();
                    self.adopt(Tag::NOBR);
                    self.reconstruct_formatting();
                }
                self.insert_formatting();
                is_correct
            }
            Tag::APPLET | Tag::MARQUEE | Tag::OBJECT => {
                self.reconstruct_formatting();
                self.insert_from_token();
                self.formatting.push(None);
                self.allows_frameset = false;
                true
            }
            Tag::TABLE => {
                if !self.has_quirks() {
                    self.close_paragraph();
                }
                self.allows_frameset = false;
                self.insert_and_go(Mode::InTable)
            }
            Tag::AREA | Tag::BR | Tag::EMBED | Tag::IMG | Tag::IMAGE | Tag::KEYGEN | Tag::WBR => {
                let is_correct = tag != Tag::IMAGE;
                if !is_correct {
                    self.error();
                    if let Some(start) = self.start_tag() {
                        start.tag = Tag::IMG;
                    }
                }
                self.reconstruct_formatting();
                self.allows_frameset = false;
                self.insert_alone();
                is_correct
            }
            Tag::INPUT => {
                if !self.is_hidden_input() {
                    self.allows_frameset = false;
                }
                self.reconstruct_formatting();
                self.insert_alone()
            }
            Tag::PARAM | Tag::SOURCE | Tag::TRACK => self.insert_alone(),
            Tag::HR => {
                let is_correct = self.close_paragraph();
                self.allows_frameset = false;
                self.insert_alone();
                is_correct
            }
            Tag::TEXTAREA | Tag::XMP | Tag::IFRAME | Tag::NOEMBED => self.start_raw_text(tag),
            Tag::SELECT => {
                self.reconstruct_formatting();
                self.allows_frameset = false;
                let is_in_table = matches!(
                    self.mode,
                    Mode::InTable
                        | Mode::InCaption
                        | Mode::InTableBody
                        | Mode::InRow
                        | Mode::InCell
                );
                self.insert_and_go(if is_in_table { Mode::InSelectInTable } else { Mode::InSelect })
            }
            Tag::OPTION | Tag::OPTGROUP => {
                if self.here() == Some(Tag::OPTION) {
                    self.pop();
                }
                self.reconstruct_formatting();
                self.insert_from_token();
                true
            }
            Tag::RB | Tag::RP | Tag::RT | Tag::RTC => {
                let may_be_in_rtc = matches!(tag, Tag::RT | Tag::RP);
                if self.is_in_scope(Tag::RUBY) {
                    self.close_implied(if may_be_in_rtc { Tag::RTC } else { Tag::LAST });
                }
                let is_correct =
                    !may_be_in_rtc || matches!(self.here(), Some(Tag::RUBY | Tag::RTC));
                if !is_correct {
                    self.error();
                }
                self.insert_from_token();
                is_correct
            }
            Tag::MATH | Tag::SVG => {
                self.reconstruct_formatting();
                self.start_foreign(if tag == Tag::SVG { Namespace::Svg } else { Namespace::MathMl })
            }
            Tag::CAPTION
            | Tag::COL
            | Tag::COLGROUP
            | Tag::FRAME
            | Tag::HEAD
            | Tag::TBODY
            | Tag::TD
            | Tag::TFOOT
            | Tag::TH
            | Tag::THEAD
            | Tag::TR => self.refuse(),
            _ => {
                self.reconstruct_formatting();
                self.insert_from_token();
                true
            }
        }
    }

    fn is_hidden_input(&mut self) -> bool {
        self.start_tag().is_some_and(|start| attribute_is(&start.attributes, "type", "hidden"))
    }

    fn start_raw_text(&mut self, tag: Tag) -> bool {
        if tag != Tag::NOEMBED {
            self.allows_frameset = false;
        }
        if self.closes_itself() {
            self.insert_from_token();
            return true;
        }
        let mut is_correct = true;
        if tag == Tag::XMP {
            is_correct = self.close_paragraph();
            self.reconstruct_formatting();
        }
        self.skips_line_feed = tag == Tag::TEXTAREA;
        self.insert_with_text(if tag == Tag::TEXTAREA { State::RcData } else { State::RawText });
        is_correct
    }

    fn start_foreign(&mut self, namespace: Namespace) -> bool {
        self.adjust_attributes(namespace);
        self.insert_foreign(namespace);
        if self.start_tag().is_some_and(|start| start.is_self_closing) {
            self.pop();
            self.acknowledge();
        }
        true
    }

    fn end_in_body(&mut self, tag: Tag) -> bool {
        match tag {
            Tag::TEMPLATE => self.in_head(),
            Tag::BODY | Tag::HTML => {
                if !self.is_in_scope(Tag::BODY) {
                    return self.refuse();
                }
                let is_correct = self
                    .open
                    .iter()
                    .all(|&id| self.html_tag(id).is_some_and(may_stay_open_in_body));
                if !is_correct {
                    self.error();
                }
                self.mode = Mode::AfterBody;
                if tag == Tag::HTML {
                    self.reprocesses = true;
                } else if let Some(body) = self.body() {
                    self.record_end(body);
                }
                is_correct
            }
            Tag::ADDRESS
            | Tag::ARTICLE
            | Tag::ASIDE
            | Tag::BLOCKQUOTE
            | Tag::BUTTON
            | Tag::CENTER
            | Tag::DETAILS
            | Tag::DIALOG
            | Tag::DIR
            | Tag::DIV
            | Tag::DL
            | Tag::FIELDSET
            | Tag::FIGCAPTION
            | Tag::FIGURE
            | Tag::FOOTER
            | Tag::HEADER
            | Tag::HGROUP
            | Tag::LISTING
            | Tag::MAIN
            | Tag::MENU
            | Tag::NAV
            | Tag::OL
            | Tag::PRE
            | Tag::SEARCH
            | Tag::SECTION
            | Tag::SUMMARY
            | Tag::UL => {
                if !self.is_in_scope(tag) {
                    return self.refuse();
                }
                self.close(tag);
                true
            }
            Tag::FORM => self.end_form(),
            Tag::P => {
                if self.is_in_button_scope(Tag::P) {
                    return self.close(Tag::P);
                }
                self.error();
                self.insert_implied(Tag::P, flag::CONVERTED_FROM_END_TAG);
                self.reprocesses = true;
                false
            }
            Tag::LI if self.is_in_list_scope(Tag::LI) => self.close(tag),
            Tag::DD | Tag::DT if self.is_in_scope(tag) => self.close(tag),
            Tag::LI | Tag::DD | Tag::DT => self.refuse(),
            Tag::H1 | Tag::H2 | Tag::H3 | Tag::H4 | Tag::H5 | Tag::H6 => {
                if !self.has_heading_in_scope() {
                    return self.refuse();
                }
                self.close_implied(Tag::LAST);
                let is_correct = self.here() == Some(tag);
                if !is_correct {
                    self.error();
                }
                self.pop_through(is_heading);
                is_correct
            }
            Tag::A
            | Tag::B
            | Tag::BIG
            | Tag::CODE
            | Tag::EM
            | Tag::FONT
            | Tag::I
            | Tag::NOBR
            | Tag::S
            | Tag::SMALL
            | Tag::STRIKE
            | Tag::STRONG
            | Tag::TT
            | Tag::U => self.adopt(tag),
            Tag::APPLET | Tag::MARQUEE | Tag::OBJECT => {
                if !self.is_in_table_scope(tag) {
                    return self.refuse();
                }
                self.close(tag);
                self.clear_formatting();
                true
            }
            Tag::BR => {
                self.error();
                self.reconstruct_formatting();
                self.insert_implied(Tag::BR, flag::CONVERTED_FROM_END_TAG);
                self.pop();
                false
            }
            Tag::IFRAME | Tag::NOEMBED | Tag::TEXTAREA | Tag::XMP
                if self.settings.uses_xhtml_rules && self.token.is_injected =>
            {
                self.pop();
                true
            }
            _ => self.end_other(tag),
        }
    }

    fn end_form(&mut self) -> bool {
        if self.has_open(Tag::TEMPLATE) {
            if !self.is_in_scope(Tag::FORM) {
                return self.refuse();
            }
            self.close_implied(Tag::LAST);
            let is_correct = self.here() == Some(Tag::FORM);
            if !is_correct {
                self.error();
            }
            self.pop_through(|tag| tag == Tag::FORM);
            return is_correct;
        }
        let Some(form) = self.form.take().filter(|&form| self.is_node_in_scope(form)) else {
            return self.refuse();
        };
        // Only the form is closed, and not what is open inside it.
        self.flush_text();
        self.close_implied(Tag::LAST);
        let is_correct = self.current() == Some(form);
        if !is_correct {
            self.error();
        }
        self.remove_open(form);
        is_correct
    }

    fn end_other(&mut self, tag: Tag) -> bool {
        for index in (0..self.open.len()).rev() {
            let id = self.open[index];
            if self.html_tag(id) == Some(tag) {
                self.close_implied(tag);
                while self.pop().is_some_and(|popped| popped != id) {}
                return true;
            }
            if self.is_special(id) {
                break;
            }
        }
        self.refuse()
    }

    fn in_text(&mut self) -> bool {
        match self.seen() {
            Character | Space => return self.insert_text(),
            Eof => {
                self.error();
                self.reprocesses = true;
            }
            _ => {}
        }
        self.pop();
        self.mode = self.original_mode;
        true
    }

    // Tables.

    /// Goes back to one of these, or to the page or a template.
    fn back_to(&mut self, is_it: impl Fn(Tag) -> bool) {
        self.pop_until(|tag| is_it(tag) || matches!(tag, Tag::HTML | Tag::TEMPLATE));
    }

    fn back_to_table(&mut self) {
        self.back_to(|tag| tag == Tag::TABLE);
    }

    fn back_to_table_body(&mut self) {
        self.back_to(|tag| matches!(tag, Tag::TBODY | Tag::TFOOT | Tag::THEAD));
    }

    fn close_table(&mut self) -> bool {
        let is_open = self.is_in_table_scope(Tag::TABLE);
        if is_open {
            self.pop_through(|tag| tag == Tag::TABLE);
            self.reset_mode();
        }
        is_open
    }

    fn in_table(&mut self) -> bool {
        match self.seen() {
            Character | Space => {
                self.original_mode = self.mode;
                return self.go(Mode::InTableText);
            }
            Doctype => return self.refuse(),
            Comment => return self.insert_comment(None),
            Eof => return self.in_body(),
            Start(Tag::CAPTION) => {
                self.back_to_table();
                self.formatting.push(None);
                return self.insert_and_go(Mode::InCaption);
            }
            Start(Tag::COLGROUP) => {
                self.back_to_table();
                return self.insert_and_go(Mode::InColumnGroup);
            }
            Start(Tag::COL) => {
                self.back_to_table();
                self.insert_implied(Tag::COLGROUP, flag::IMPLIED);
                return self.go(Mode::InColumnGroup);
            }
            Start(Tag::TBODY | Tag::TFOOT | Tag::THEAD) => {
                self.back_to_table();
                return self.insert_and_go(Mode::InTableBody);
            }
            Start(Tag::TD | Tag::TH | Tag::TR) => {
                self.back_to_table();
                self.insert_implied(Tag::TBODY, flag::IMPLIED);
                return self.go(Mode::InTableBody);
            }
            Start(Tag::TABLE) => {
                self.error();
                if self.close_table() {
                    self.reprocesses = true;
                } else {
                    self.ignore();
                }
                return false;
            }
            Start(Tag::STYLE | Tag::SCRIPT | Tag::TEMPLATE) | End(Tag::TEMPLATE) => {
                return self.in_head();
            }
            Start(Tag::FORM) => {
                if self.form.is_some() || self.has_open(Tag::TEMPLATE) {
                    return self.refuse();
                }
                self.error();
                self.form = Some(self.insert_from_token());
                self.pop();
                return false;
            }
            Start(Tag::INPUT) if self.is_hidden_input() => {
                self.error();
                self.insert_void();
                return false;
            }
            End(Tag::TABLE) => {
                let is_correct = self.close_table();
                if !is_correct {
                    self.error();
                }
                return is_correct;
            }
            End(
                Tag::BODY
                | Tag::CAPTION
                | Tag::COL
                | Tag::COLGROUP
                | Tag::HTML
                | Tag::TBODY
                | Tag::TD
                | Tag::TFOOT
                | Tag::TH
                | Tag::THEAD
                | Tag::TR,
            ) => return self.refuse(),
            _ => {}
        }
        self.error();
        self.foster_parents = true;
        let is_correct = self.in_body();
        self.foster_parents = false;
        is_correct
    }

    fn in_table_text(&mut self) -> bool {
        match self.seen() {
            Null => return self.refuse(),
            Character | Space => return self.insert_text(),
            _ => {}
        }
        if self.has_visible_text() {
            self.foster_parents = true;
            self.reconstruct_formatting();
        }
        self.flush_text();
        self.foster_parents = false;
        self.go(self.original_mode)
    }

    fn leave_caption(&mut self) {
        self.pop_through(|tag| tag == Tag::CAPTION);
        self.clear_formatting();
        self.mode = Mode::InTable;
    }

    fn in_caption(&mut self) -> bool {
        match self.seen() {
            Start(
                Tag::CAPTION
                | Tag::COL
                | Tag::COLGROUP
                | Tag::TBODY
                | Tag::TD
                | Tag::TFOOT
                | Tag::TH
                | Tag::THEAD
                | Tag::TR,
            )
            | End(Tag::TABLE) => {
                if !self.is_in_table_scope(Tag::CAPTION) {
                    return self.refuse();
                }
                self.leave_caption();
                self.reprocesses = true;
                true
            }
            End(Tag::CAPTION) => {
                if !self.is_in_table_scope(Tag::CAPTION) {
                    return self.refuse();
                }
                self.close_implied(Tag::LAST);
                if self.here() != Some(Tag::CAPTION) {
                    self.error();
                }
                self.leave_caption();
                true
            }
            End(
                Tag::BODY
                | Tag::COL
                | Tag::COLGROUP
                | Tag::HTML
                | Tag::TBODY
                | Tag::TD
                | Tag::TFOOT
                | Tag::TH
                | Tag::THEAD
                | Tag::TR,
            ) => self.refuse(),
            _ => self.in_body(),
        }
    }

    fn in_column_group(&mut self) -> bool {
        let is_in_group = self.here() == Some(Tag::COLGROUP);
        match self.seen() {
            Space => return self.insert_text(),
            Doctype => return self.refuse(),
            Comment => return self.insert_comment(None),
            Eof | Start(Tag::HTML) => return self.in_body(),
            Start(Tag::COL) => return self.insert_alone(),
            Start(Tag::TEMPLATE) | End(Tag::TEMPLATE) => return self.in_head(),
            End(Tag::COLGROUP) if is_in_group => {
                self.pop();
                self.mode = Mode::InTable;
                return false;
            }
            End(Tag::COL) => return self.refuse(),
            _ => {}
        }
        if !is_in_group {
            return self.refuse();
        }
        self.pop();
        self.go(Mode::InTable)
    }

    fn in_table_body(&mut self) -> bool {
        match self.seen() {
            Start(Tag::TR) => {
                self.back_to_table_body();
                self.insert_and_go(Mode::InRow)
            }
            Start(Tag::TD | Tag::TH) => {
                self.error();
                self.back_to_table_body();
                self.insert_implied(Tag::TR, flag::IMPLIED);
                self.reprocess_in(Mode::InRow);
                false
            }
            Start(
                Tag::CAPTION | Tag::COL | Tag::COLGROUP | Tag::TBODY | Tag::TFOOT | Tag::THEAD,
            )
            | End(Tag::TABLE) => {
                let is_open = [Tag::TBODY, Tag::THEAD, Tag::TFOOT]
                    .iter()
                    .any(|&tag| self.is_in_table_scope(tag));
                if !is_open {
                    return self.refuse();
                }
                self.back_to_table_body();
                self.pop();
                self.go(Mode::InTable)
            }
            End(tag @ (Tag::TBODY | Tag::TFOOT | Tag::THEAD)) => {
                if !self.is_in_table_scope(tag) {
                    return self.refuse();
                }
                self.back_to_table_body();
                self.pop();
                self.mode = Mode::InTable;
                true
            }
            End(
                Tag::BODY
                | Tag::CAPTION
                | Tag::COL
                | Tag::TR
                | Tag::COLGROUP
                | Tag::HTML
                | Tag::TD
                | Tag::TH,
            ) => self.refuse(),
            _ => self.in_table(),
        }
    }

    fn leave_row(&mut self) {
        self.back_to(|tag| tag == Tag::TR);
        self.pop();
        self.mode = Mode::InTableBody;
    }

    fn in_row(&mut self) -> bool {
        match self.seen() {
            Start(Tag::TH | Tag::TD) => {
                self.back_to(|tag| tag == Tag::TR);
                self.insert_and_go(Mode::InCell);
                self.formatting.push(None);
                true
            }
            Start(
                Tag::CAPTION
                | Tag::COL
                | Tag::COLGROUP
                | Tag::TBODY
                | Tag::TFOOT
                | Tag::THEAD
                | Tag::TR,
            )
            | End(Tag::TABLE | Tag::TR | Tag::TBODY | Tag::TFOOT | Tag::THEAD) => {
                let section = match self.seen() {
                    End(tag @ (Tag::TBODY | Tag::TFOOT | Tag::THEAD)) => Some(tag),
                    _ => None,
                };
                if section.is_some_and(|tag| !self.is_in_table_scope(tag))
                    || !self.is_in_table_scope(Tag::TR)
                {
                    return self.refuse();
                }
                self.leave_row();
                self.reprocesses = !matches!(self.seen(), End(Tag::TR));
                true
            }
            End(
                Tag::BODY | Tag::CAPTION | Tag::COL | Tag::COLGROUP | Tag::HTML | Tag::TD | Tag::TH,
            ) => self.refuse(),
            _ => self.in_table(),
        }
    }

    fn close_cell(&mut self, cell: Tag) -> bool {
        self.close_implied(Tag::LAST);
        let is_correct = self.here() == Some(cell);
        if !is_correct {
            self.error();
        }
        self.pop_through(|tag| tag == cell);
        self.clear_formatting();
        self.mode = Mode::InRow;
        is_correct
    }

    fn close_current_cell(&mut self) -> bool {
        self.reprocesses = true;
        let is_data = self.is_in_table_scope(Tag::TD);
        self.close_cell(if is_data { Tag::TD } else { Tag::TH })
    }

    fn in_cell(&mut self) -> bool {
        match self.seen() {
            Start(
                Tag::CAPTION
                | Tag::COL
                | Tag::COLGROUP
                | Tag::TBODY
                | Tag::TD
                | Tag::TFOOT
                | Tag::TH
                | Tag::THEAD
                | Tag::TR,
            ) => {
                if !self.is_in_table_scope(Tag::TH) && !self.is_in_table_scope(Tag::TD) {
                    return self.refuse();
                }
                self.close_current_cell()
            }
            End(tag @ (Tag::TD | Tag::TH)) => {
                if !self.is_in_table_scope(tag) {
                    return self.refuse();
                }
                self.close_cell(tag)
            }
            End(Tag::BODY | Tag::CAPTION | Tag::COL | Tag::COLGROUP | Tag::HTML) => self.refuse(),
            End(tag @ (Tag::TABLE | Tag::TBODY | Tag::TFOOT | Tag::THEAD | Tag::TR)) => {
                if !self.is_in_table_scope(tag) {
                    return self.refuse();
                }
                self.close_current_cell()
            }
            _ => self.in_body(),
        }
    }

    // Lists to choose from.

    fn close_select(&mut self) {
        self.pop_through(|tag| tag == Tag::SELECT);
        self.reset_mode();
    }

    fn in_select(&mut self) -> bool {
        let here = self.here();
        match self.seen() {
            Null | Doctype => self.refuse(),
            Character | Space => self.insert_text(),
            Comment => self.insert_comment(None),
            Eof | Start(Tag::HTML) => self.in_body(),
            Start(tag @ (Tag::OPTION | Tag::OPTGROUP)) => {
                if here == Some(Tag::OPTION) {
                    self.pop();
                }
                if tag == Tag::OPTGROUP && self.here() == Some(Tag::OPTGROUP) {
                    self.pop();
                }
                self.insert_from_token();
                true
            }
            Start(Tag::SELECT) => {
                self.refuse();
                if self.is_in_select_scope() {
                    self.close_select();
                }
                false
            }
            Start(Tag::INPUT | Tag::KEYGEN | Tag::TEXTAREA) => {
                if !self.is_in_select_scope() {
                    return self.refuse();
                }
                self.error();
                self.close_select();
                self.reprocesses = true;
                false
            }
            Start(Tag::SCRIPT | Tag::TEMPLATE) | End(Tag::TEMPLATE) => self.in_head(),
            End(Tag::OPTGROUP) => {
                let around = self.open.len().checked_sub(2).map(|index| self.open[index]);
                if here == Some(Tag::OPTION)
                    && around.and_then(|id| self.html_tag(id)) == Some(Tag::OPTGROUP)
                {
                    self.pop();
                }
                if self.here() != Some(Tag::OPTGROUP) {
                    return self.refuse();
                }
                self.pop();
                true
            }
            End(Tag::OPTION) if here == Some(Tag::OPTION) => {
                self.pop();
                true
            }
            End(Tag::SELECT) if self.is_in_select_scope() => {
                self.close_select();
                true
            }
            _ => self.refuse(),
        }
    }

    fn in_select_in_table(&mut self) -> bool {
        let (tag, is_start) = match self.seen() {
            Start(tag) => (tag, true),
            End(tag) => (tag, false),
            _ => return self.in_select(),
        };
        if !matches!(
            tag,
            Tag::CAPTION
                | Tag::TABLE
                | Tag::TBODY
                | Tag::TFOOT
                | Tag::THEAD
                | Tag::TR
                | Tag::TD
                | Tag::TH
        ) {
            return self.in_select();
        }
        if !is_start && !self.is_in_table_scope(tag) {
            return self.refuse();
        }
        self.error();
        self.close_select();
        self.reprocesses = true;
        false
    }

    fn in_template(&mut self) -> bool {
        let mode = match self.seen() {
            Space | Character | Comment | Doctype => return self.in_body(),
            CData | Null => return false,
            Eof => {
                if !self.has_open(Tag::TEMPLATE) {
                    return true;
                }
                self.error();
                self.leave_template();
                self.reprocesses = true;
                return false;
            }
            Start(
                Tag::BASE
                | Tag::BASEFONT
                | Tag::BGSOUND
                | Tag::LINK
                | Tag::META
                | Tag::NOFRAMES
                | Tag::SCRIPT
                | Tag::STYLE
                | Tag::TEMPLATE
                | Tag::TITLE,
            )
            | End(Tag::TEMPLATE) => return self.in_head(),
            Start(Tag::CAPTION | Tag::COLGROUP | Tag::TBODY | Tag::TFOOT | Tag::THEAD) => {
                Mode::InTable
            }
            Start(Tag::COL) => Mode::InColumnGroup,
            Start(Tag::TR) => Mode::InTableBody,
            Start(Tag::TD | Tag::TH) => Mode::InRow,
            Start(_) => Mode::InBody,
            End(_) => return self.refuse(),
        };
        self.template_modes.pop();
        self.template_modes.push(mode);
        self.go(mode)
    }

    // After the body, and frames.

    fn end_page(&mut self, mode: Mode) -> bool {
        self.mode = mode;
        if let Some(&page) = self.open.first() {
            self.record_end(page);
        }
        true
    }

    /// Goes back to the body, with a token that should not come after it.
    fn return_to_body(&mut self) -> bool {
        self.error();
        self.reprocess_in(Mode::InBody);
        false
    }

    fn after_body(&mut self) -> bool {
        match self.seen() {
            Eof => true,
            Space | Start(Tag::HTML) => self.in_body(),
            Comment => self.insert_comment(self.root),
            Doctype => self.refuse(),
            End(Tag::HTML) if self.context.is_some() => self.refuse(),
            End(Tag::HTML) => self.end_page(Mode::AfterAfterBody),
            _ => self.return_to_body(),
        }
    }

    fn in_frameset(&mut self) -> bool {
        match self.seen() {
            Space => self.insert_text(),
            Comment => self.insert_comment(None),
            Start(Tag::HTML) => self.in_body(),
            Start(Tag::FRAMESET) => {
                self.insert_from_token();
                true
            }
            Start(Tag::FRAME) => self.insert_alone(),
            Start(Tag::NOFRAMES) => self.in_head(),
            End(Tag::FRAMESET) if self.here() != Some(Tag::HTML) => {
                self.pop();
                if self.context.is_none() && self.here() != Some(Tag::FRAMESET) {
                    self.mode = Mode::AfterFrameset;
                }
                true
            }
            Eof if self.here() == Some(Tag::HTML) => true,
            _ => self.refuse(),
        }
    }

    fn after_frameset(&mut self) -> bool {
        match self.seen() {
            Space => self.insert_text(),
            Comment => self.insert_comment(None),
            Start(Tag::HTML) => self.in_body(),
            Start(Tag::NOFRAMES) => self.in_head(),
            End(Tag::HTML) => self.end_page(Mode::AfterAfterFrameset),
            Eof => true,
            _ => self.refuse(),
        }
    }

    fn after_after_body(&mut self) -> bool {
        match self.seen() {
            Comment => self.insert_comment(Some(DOCUMENT)),
            Doctype | Space | Start(Tag::HTML) => self.in_body(),
            Eof => true,
            _ => self.return_to_body(),
        }
    }

    fn after_after_frameset(&mut self) -> bool {
        match self.seen() {
            Comment => self.insert_comment(Some(DOCUMENT)),
            Doctype | Space | Start(Tag::HTML) => self.in_body(),
            Start(Tag::NOFRAMES) => self.in_head(),
            Eof => true,
            _ => self.refuse(),
        }
    }

    // SVG and MathML.

    /// Handles a token inside this element, which is not one of HTML.
    pub(crate) fn in_foreign(&mut self, inside: Option<Id>) -> bool {
        let ends_foreign = match self.seen() {
            Null => {
                self.error();
                self.insert_character();
                return false;
            }
            Space => return self.insert_text(),
            CData | Character => {
                self.allows_frameset = false;
                return self.insert_text();
            }
            Comment => return self.insert_comment(None),
            Doctype => return self.refuse(),
            Start(Tag::FONT) => self.start_tag().is_some_and(|start| {
                ["color", "face", "size"].iter().any(|name| has_attribute(&start.attributes, name))
            }),
            Start(tag) => leaves_foreign(tag),
            End(tag) => matches!(tag, Tag::P | Tag::BR),
            Eof => false,
        };
        if ends_foreign {
            self.error();
            while self.current().is_some_and(|id| !self.is_html_or_takes_it(id)) {
                self.pop();
            }
            return self.handle_html();
        }
        if let Start(_) = self.seen() {
            let namespace = inside.map_or(Namespace::Html, |id| self.element(id).namespace);
            return self.start_foreign(namespace);
        }
        self.end_in_foreign()
    }

    /// Closes the element with the name that is written in the end tag.
    fn end_in_foreign(&mut self) -> bool {
        let wanted = name_in_tag(self.text_of(self.token.original));
        let is_it = |parser: &Self, id: Id| {
            let name = name_in_tag(parser.text_of(parser.element(id).original_tag));
            name.eq_ignore_ascii_case(wanted)
        };
        let is_correct = self.current().is_some_and(|id| is_it(self, id));
        if !is_correct {
            self.error();
        }
        for index in (1..self.open.len()).rev() {
            let id = self.open[index];
            // The current element is looked at even when it is one of HTML.
            if index + 1 < self.open.len() && self.html_tag(id).is_some() {
                break;
            }
            if is_it(self, id) {
                while self.pop().is_some_and(|popped| popped != id) {}
                return is_correct;
            }
        }
        self.handle_html() && is_correct
    }
}
