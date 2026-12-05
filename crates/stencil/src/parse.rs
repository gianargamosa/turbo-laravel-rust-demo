use memchr::memchr;

use crate::expr::{self, Expr, Scope};

/// A parse or render failure: the message and the byte offset in the template it happened at.
/// The line is worked out from the offset only when the error is reported.
pub(crate) type Fail = (String, u32);

/// A range of the template's source. Text and names point into the source rather than being
/// copied out of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Span {
    start: u32,
    end: u32,
}

impl Span {
    #[expect(clippy::cast_possible_truncation, reason = "templates are checked to be under 4 GiB")]
    pub(crate) const fn new(start: usize, end: usize) -> Self {
        Self {
            start: start as u32,
            end: end as u32,
        }
    }

    /// The span of `part`, which must be a slice of `source`.
    pub(crate) fn of(source: &str, part: &str) -> Self {
        let start = part.as_ptr() as usize - source.as_ptr() as usize;
        Self::new(start, start + part.len())
    }

    #[inline]
    pub(crate) fn get(self, source: &str) -> &str {
        &source[self.start as usize..self.end as usize]
    }

    const fn start(self) -> usize {
        self.start as usize
    }
}

/// The 1-based line that `offset` falls on.
pub(crate) fn line_at(source: &str, offset: u32) -> u32 {
    let end = (offset as usize).min(source.len());
    let newlines = memchr::memchr_iter(b'\n', &source.as_bytes()[..end]).count();
    u32::try_from(newlines + 1).unwrap_or(u32::MAX)
}

/// The 1-based column, in characters, that `offset` falls on.
pub(crate) fn column_at(source: &str, offset: u32) -> u32 {
    let mut end = (offset as usize).min(source.len());
    while !source.is_char_boundary(end) {
        end -= 1;
    }
    let line_start = memchr::memrchr(b'\n', &source.as_bytes()[..end]).map_or(0, |newline| newline + 1);
    u32::try_from(source[line_start..end].chars().count() + 1).unwrap_or(u32::MAX)
}

/// How deeply directives and components may nest in one template, which keeps a hostile
/// template from overflowing the stack while it's parsed or rendered.
const MAX_NESTING: usize = 128;

#[expect(clippy::cast_possible_truncation, reason = "templates are checked to be under 4 GiB")]
const fn offset(pos: usize) -> u32 {
    pos as u32
}

#[derive(Debug)]
pub(crate) enum Node {
    Text(Span),
    Print(Expr, u32),
    /// A value printed inside a quoted attribute, where even safe markup is escaped, since it
    /// can't close the quotes.
    PrintInAttribute(Expr, u32),
    /// An attribute whose whole value is one `{{ }}`: left out when `null`, and when `false`
    /// unless it's an `aria-` or `data-` attribute.
    Attr {
        prefix: Span,
        name: Span,
        keeps_booleans: bool,
        value: Expr,
        at: u32,
    },
    If {
        branches: Vec<(Expr, u32, Vec<Node>)>,
        otherwise: Vec<Node>,
    },
    For {
        keyed: bool,
        items: Expr,
        body: Vec<Node>,
        empty: Vec<Node>,
        at: u32,
    },
    Switch {
        subject: Expr,
        cases: Vec<(Vec<Expr>, Vec<Node>)>,
        default: Vec<Node>,
        at: u32,
    },
    Let(Expr, u32),
    /// `@break` and `@continue`, with an optional condition.
    Break(Option<Expr>, u32),
    Continue(Option<Expr>, u32),
    /// `@push ('name')`: the body is added to the stack named `name`, or put before what was
    /// pushed with `@prepend ('name')`.
    Push {
        name: Box<str>,
        body: Vec<Node>,
        prepend: bool,
    },
    /// `@once`: the body renders the first time the render reaches it, and never again, even
    /// from another component or loop pass.
    Once {
        body: Vec<Node>,
        at: u32,
    },
    /// `@stack ('name')`: where everything pushed to `name` goes, once the page is rendered.
    Stack(Box<str>),
    /// Where the block with this index in [`Parsed::blocks`] goes. The most derived template's
    /// version of it renders there.
    Block(usize),
    /// Inside a block, the version of the block that it overrides.
    Parent,
    /// Another template, which sees this one's data and locals, and the object's entries.
    Include {
        name: Expr,
        with: Option<Expr>,
        locals: Vec<(Box<str>, usize)>,
        at: u32,
    },
    /// `<x-name ..>`: renders `components.name` with the attributes as its data, each
    /// `<x-slot:name>` as `name`, and the rest of the body as its `slot`.
    Component {
        name: Box<str>,
        attributes: Vec<(Span, Expr)>,
        slots: Vec<(Box<str>, Vec<Node>)>,
        body: Vec<Node>,
        at: u32,
    },
    /// `<x-slot:name>`, which only lasts until its component takes it out of its body.
    Slot {
        name: Box<str>,
        body: Vec<Node>,
        at: u32,
    },
}

/// A `@block`: its name and its body, which renders without the locals around it.
#[derive(Debug)]
pub(crate) struct Block {
    pub(crate) name: Box<str>,
    pub(crate) body: Vec<Node>,
}

#[derive(Debug)]
pub(crate) struct Parsed {
    pub(crate) nodes: Vec<Node>,
    pub(crate) blocks: Vec<Block>,
    pub(crate) extends: Option<(Expr, u32)>,
    pub(crate) props: Option<Props>,
}

/// A component's `@props ({ name: null, type: 'text' })`: the attributes it takes as variables,
/// with their defaults, which its `attributes` leave out.
#[derive(Debug)]
pub(crate) struct Props {
    pub(crate) names: Vec<(Box<str>, Expr)>,
    pub(crate) at: u32,
}

pub(crate) fn parse(source: &str, functions: &crate::Names) -> Result<Parsed, Fail> {
    if u32::try_from(source.len()).is_err() {
        return Err(("templates must be smaller than 4 GiB".into(), 0));
    }
    let tokens = Lexer::new(source).run()?;
    let mut builder = Builder {
        tokens: tokens.into_iter(),
        scope: Scope::new(source, functions),
        blocks: Vec::new(),
        extends: None,
        props: None,
        block_depth: 0,
        loop_depth: 0,
        nesting: 0,
    };
    let nodes = builder.block(None, &[])?.0;
    if let Some(at) = stray_slot(&nodes).or_else(|| builder.blocks.iter().find_map(|block| stray_slot(&block.body))) {
        return Err(("an `<x-slot>` goes directly inside a component's tag".into(), at));
    }

    if builder.extends.is_some()
        && let Some(at) = nodes.iter().find_map(|node| match node {
            Node::Text(text) if text.get(source).trim().is_empty() => None,
            Node::Text(text) => Some(offset(
                text.start() + text.get(source).len() - text.get(source).trim_start().len(),
            )),
            Node::Block(_) => None,
            Node::Print(_, at) | Node::Let(_, at) => Some(*at),
            _ => Some(0),
        })
    {
        return Err((
            "a template that `@extends` another can only hold `@block`s outside them".into(),
            at,
        ));
    }

    Ok(Parsed {
        nodes,
        blocks: builder.blocks,
        extends: builder.extends,
        props: builder.props,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keyword {
    If,
    ElseIf,
    Else,
    EndIf,
    For,
    Empty,
    EndFor,
    Switch,
    Case,
    Default,
    EndSwitch,
    Let,
    Extends,
    Block,
    EndBlock,
    Parent,
    Include,
    Unless,
    EndUnless,
    Break,
    Continue,
    Push,
    EndPush,
    Prepend,
    EndPrepend,
    Stack,
    Once,
    EndOnce,
    Props,
    /// The closing tag of a component, `</x-name>`, whose name is the argument.
    EndComponent,
}

impl Keyword {
    fn named(word: &str) -> Option<Self> {
        Some(match word {
            "if" => Self::If,
            "elseif" => Self::ElseIf,
            "else" => Self::Else,
            "endif" => Self::EndIf,
            "for" => Self::For,
            "empty" => Self::Empty,
            "endfor" => Self::EndFor,
            "switch" => Self::Switch,
            "case" => Self::Case,
            "default" => Self::Default,
            "endswitch" => Self::EndSwitch,
            "let" => Self::Let,
            "extends" => Self::Extends,
            "block" => Self::Block,
            "endblock" => Self::EndBlock,
            "parent" => Self::Parent,
            "include" => Self::Include,
            "unless" => Self::Unless,
            "endunless" => Self::EndUnless,
            "break" => Self::Break,
            "continue" => Self::Continue,
            "push" => Self::Push,
            "endpush" => Self::EndPush,
            "prepend" => Self::Prepend,
            "endprepend" => Self::EndPrepend,
            "stack" => Self::Stack,
            "once" => Self::Once,
            "endonce" => Self::EndOnce,
            "props" => Self::Props,
            _ => return None,
        })
    }

    const fn name(self) -> &'static str {
        match self {
            Self::If => "@if",
            Self::ElseIf => "@elseif",
            Self::Else => "@else",
            Self::EndIf => "@endif",
            Self::For => "@for",
            Self::Empty => "@empty",
            Self::EndFor => "@endfor",
            Self::Switch => "@switch",
            Self::Case => "@case",
            Self::Default => "@default",
            Self::EndSwitch => "@endswitch",
            Self::Let => "@let",
            Self::Extends => "@extends",
            Self::Block => "@block",
            Self::EndBlock => "@endblock",
            Self::Parent => "@parent",
            Self::Include => "@include",
            Self::Unless => "@unless",
            Self::EndUnless => "@endunless",
            Self::Break => "@break",
            Self::Continue => "@continue",
            Self::Push => "@push",
            Self::EndPush => "@endpush",
            Self::Prepend => "@prepend",
            Self::EndPrepend => "@endprepend",
            Self::Stack => "@stack",
            Self::Once => "@once",
            Self::EndOnce => "@endonce",
            Self::Props => "@props",
            Self::EndComponent => "a component's closing tag",
        }
    }

    const fn takes_parentheses(self) -> bool {
        matches!(
            self,
            Self::If
                | Self::ElseIf
                | Self::For
                | Self::Switch
                | Self::Case
                | Self::Extends
                | Self::Block
                | Self::Include
                | Self::Unless
                | Self::Push
                | Self::Prepend
                | Self::Stack
                | Self::Props
        )
    }

    const fn closer(self) -> &'static str {
        match self {
            Self::For => "@endfor",
            Self::Switch => "@endswitch",
            Self::Block => "@endblock",
            Self::Unless => "@endunless",
            Self::Push => "@endpush",
            Self::Prepend => "@endprepend",
            Self::Once => "@endonce",
            _ => "@endif",
        }
    }

    const fn opener(self) -> &'static str {
        match self {
            Self::Empty | Self::EndFor | Self::Break | Self::Continue => "@for",
            Self::Case | Self::Default | Self::EndSwitch => "@switch",
            Self::EndBlock => "@block",
            Self::EndUnless => "@unless",
            Self::EndPush => "@push",
            Self::EndPrepend => "@prepend",
            Self::EndOnce => "@once",
            Self::EndComponent => "opening component tag",
            _ => "@if",
        }
    }
}

/// The bytes that can start something in each mode. Runs between them are short in markup,
/// so a table lookup per byte beats a vectorized search's setup cost.
const fn table(special: &[u8]) -> [bool; 256] {
    let mut table = [false; 256];
    let mut i = 0;
    while i < special.len() {
        table[special[i] as usize] = true;
        i += 1;
    }
    table
}

static IN_TEXT: [bool; 256] = table(b"{@<");
static IN_TAG: [bool; 256] = table(b"{\"'>");
static IN_DOUBLE_QUOTES: [bool; 256] = table(b"{\"");
static IN_SINGLE_QUOTES: [bool; 256] = table(b"{'");
static IN_RAW: [bool; 256] = table(b"{<");

fn find(bytes: &[u8], table: &[bool; 256]) -> Option<usize> {
    bytes.iter().position(|byte| table[usize::from(*byte)])
}

/// A piece of the template. Everything borrows from the source.
enum Token<'s> {
    Text(Span),
    /// An expression to print, and whether it's inside a quoted attribute value.
    Print(&'s str, u32, bool),
    Attr {
        prefix: Span,
        name: Span,
        source: &'s str,
        at: u32,
    },
    Directive(Keyword, &'s str, u32),
    Component {
        name: &'s str,
        attributes: Vec<(&'s str, Attribute<'s>)>,
        closed: bool,
        at: u32,
    },
}

/// A component's attribute: `name="text {{ expr }}"`, `:name="expr"`, or a bare `name`.
enum Attribute<'s> {
    Text(&'s str),
    Expr(&'s str),
    True,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Text,
    /// Inside a tag, and inside a quoted attribute value when `quote` isn't 0. Directives aren't
    /// read here, so classes such as `@container` stay as they are.
    Tag {
        quote: u8,
        raw: Option<&'static str>,
    },
    /// Inside `<script>` or `<style>`, until the closing tag.
    Raw(&'static str),
}

struct Lexer<'s> {
    source: &'s str,
    pos: usize,
    /// Where the text not yet emitted starts.
    text_start: usize,
    tokens: Vec<Token<'s>>,
    mode: Mode,
}

impl<'s> Lexer<'s> {
    fn new(source: &'s str) -> Self {
        Self {
            source,
            pos: 0,
            text_start: 0,
            tokens: Vec::with_capacity(source.len() / 24),
            mode: Mode::Text,
        }
    }

    /// Jumps from one byte that matters to the next: in text, only `{`, `@`, and `<` can start
    /// something.
    fn run(mut self) -> Result<Vec<Token<'s>>, Fail> {
        let source = self.source;
        let bytes = source.as_bytes();

        while self.pos < bytes.len() {
            let rest = &bytes[self.pos..];
            match self.mode {
                Mode::Text => {
                    let Some(next) = find(rest, &IN_TEXT) else { break };
                    self.pos += next;
                    match bytes[self.pos] {
                        b'{' => self.brace()?,
                        b'@' => {
                            if !self.directive()? {
                                self.pos += 1;
                            }
                        }
                        _ => {
                            if self.component()? {
                                continue;
                            }
                            if let Some(mode) = tag_start(&source[self.pos..]) {
                                self.mode = mode;
                            }
                            self.pos += 1;
                        }
                    }
                }
                Mode::Tag { quote: 0, raw } => {
                    let Some(next) = find(rest, &IN_TAG) else { break };
                    self.pos += next;
                    match bytes[self.pos] {
                        b'{' => self.brace()?,
                        b'>' => {
                            self.mode = raw.map_or(Mode::Text, Mode::Raw);
                            self.pos += 1;
                        }
                        quote => {
                            self.mode = Mode::Tag { quote, raw };
                            self.pos += 1;
                        }
                    }
                }
                Mode::Tag { quote, raw } => {
                    let table = if quote == b'"' {
                        &IN_DOUBLE_QUOTES
                    } else {
                        &IN_SINGLE_QUOTES
                    };
                    let Some(next) = find(rest, table) else { break };
                    self.pos += next;
                    if bytes[self.pos] == b'{' {
                        self.brace()?;
                    } else {
                        self.mode = Mode::Tag { quote: 0, raw };
                        self.pos += 1;
                    }
                }
                Mode::Raw(end) => {
                    let Some(next) = find(rest, &IN_RAW) else { break };
                    self.pos += next;
                    if bytes[self.pos] == b'{' {
                        self.brace()?;
                    } else if source[self.pos..]
                        .get(..end.len())
                        .is_some_and(|tag| tag.eq_ignore_ascii_case(end))
                    {
                        // Left for text mode to read as a closing tag.
                        self.mode = Mode::Text;
                    } else {
                        self.pos += 1;
                    }
                }
            }
        }

        self.flush(bytes.len());
        Ok(self.tokens)
    }

    /// Emits the pending text up to `end`.
    fn flush(&mut self, end: usize) {
        if end > self.text_start {
            self.tokens.push(Token::Text(Span::new(self.text_start, end)));
        }
    }

    fn brace(&mut self) -> Result<(), Fail> {
        let rest = &self.source[self.pos..];
        if rest.starts_with("{{--") {
            self.comment()
        } else if rest.starts_with("{{") {
            self.interpolation()
        } else {
            self.pos += 1;
            Ok(())
        }
    }

    /// Finishes a directive or comment from `begin` to `end`. When it's alone on its line, the
    /// whole line goes, so it leaves no blank line behind.
    fn finish(&mut self, begin: usize, end: usize) {
        let bytes = self.source.as_bytes();
        let is_blank = |byte: &&u8| matches!(**byte, b' ' | b'\t' | b'\r');
        // Both scans stop at the first byte that isn't blank, which is usually the first one.
        let before = bytes[..begin].iter().rev().find(|byte| !is_blank(byte));
        let after = bytes[end..].iter().find(|byte| !is_blank(byte));

        if matches!(before, None | Some(b'\n')) && matches!(after, None | Some(b'\n')) {
            let blank = bytes[..begin].iter().rev().take_while(is_blank).count();
            self.flush((begin - blank).max(self.text_start));
            let trailing = bytes[end..].iter().take_while(is_blank).count();
            self.pos = (end + trailing + 1).min(bytes.len());
        } else {
            self.flush(begin);
            self.pos = end;
        }
        self.text_start = self.pos;
    }

    fn comment(&mut self) -> Result<(), Fail> {
        let begin = self.pos;
        let close = find_str(self.source, begin + 4, "--}}")
            .ok_or_else(|| ("a `{{--` comment is never closed with `--}}`".to_owned(), offset(begin)))?;
        self.finish(begin, close + 4);
        Ok(())
    }

    fn interpolation(&mut self) -> Result<(), Fail> {
        let source = self.source;
        let begin = self.pos;
        let at = offset(begin);
        let end = scan(source, begin + 2, "}}").ok_or_else(|| ("`{{` is never closed with `}}`".to_owned(), at))?;
        let mut inner = &source[begin + 2..end];
        let mut after = end + 2;

        // `{{-` and `-}}` trim the whitespace before and after, as in `{{- value -}}`.
        let trim_before = inner.len() > 1 && inner.starts_with('-') && inner.as_bytes()[1].is_ascii_whitespace();
        if trim_before {
            inner = &inner[1..];
        }
        let trim_after =
            inner.len() > 1 && inner.ends_with('-') && inner.as_bytes()[inner.len() - 2].is_ascii_whitespace();
        if trim_after {
            inner = &inner[..inner.len() - 1];
        }
        let expr = inner.trim();

        if let Mode::Tag { quote, raw } = self.mode
            && quote != 0
            && source.as_bytes().get(after) == Some(&quote)
            && let Some((prefix, name)) = attribute_before(&source[self.text_start..begin], quote)
        {
            let (prefix, name) = (Span::of(source, prefix), Span::of(source, name));
            self.flush(prefix.start());
            self.tokens.push(Token::Attr {
                prefix,
                name,
                source: expr,
                at,
            });
            self.pos = after + 1;
            self.text_start = self.pos;
            self.mode = Mode::Tag { quote: 0, raw };
            return Ok(());
        }

        let bytes = source.as_bytes();
        let mut text_end = begin;
        if trim_before {
            while text_end > self.text_start && bytes[text_end - 1].is_ascii_whitespace() {
                text_end -= 1;
            }
        }
        if trim_after {
            after += bytes[after..]
                .iter()
                .take_while(|byte| byte.is_ascii_whitespace())
                .count();
        }
        self.flush(text_end);
        let in_attribute = matches!(self.mode, Mode::Tag { quote, .. } if quote != 0);
        self.tokens.push(Token::Print(expr, at, in_attribute));
        self.pos = after;
        self.text_start = after;
        Ok(())
    }

    /// Reads `<x-name ..>`, `<x-name .. />`, or `</x-name>` at `<`. Returns `false` for any
    /// other tag.
    fn component(&mut self) -> Result<bool, Fail> {
        let source = self.source;
        let begin = self.pos;
        let rest = &source[begin..];
        let closing = rest.starts_with("</x-");
        let name_start = if closing { 4 } else { 3 };
        if !(closing || rest.starts_with("<x-")) || !rest[name_start..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            return Ok(false);
        }

        let at = offset(begin);
        let is_name = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':');
        let name_len = rest.as_bytes()[name_start..].iter().take_while(|b| is_name(b)).count();
        let name = &rest[name_start..name_start + name_len];
        let mut pos = begin + name_start + name_len;
        let unclosed = || (format!("the tag `<x-{name}` is never closed with `>`"), at);

        if closing {
            pos += source[pos..].find('>').ok_or_else(unclosed)? + 1;
            self.flush(begin);
            self.tokens.push(Token::Directive(Keyword::EndComponent, name, at));
            self.pos = pos;
            self.text_start = pos;
            return Ok(true);
        }

        let mut attributes = Vec::new();
        let closed = loop {
            pos += source[pos..].len() - source[pos..].trim_start().len();
            let rest = &source[pos..];
            if rest.starts_with("/>") {
                pos += 2;
                break true;
            }
            if rest.starts_with('>') {
                pos += 1;
                break false;
            }
            if rest.is_empty() {
                return Err(unclosed());
            }

            let expression = rest.starts_with(':');
            let start = pos + usize::from(expression);
            let attribute_len = source[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '=' | '>' | '/' | '"' | '\''))
                .unwrap_or(source.len() - start);
            if attribute_len == 0 {
                return Err((format!("expected an attribute name in `<x-{name}`"), offset(pos)));
            }
            let attribute = &source[start..start + attribute_len];
            pos = start + attribute_len;

            if !source[pos..].starts_with('=') {
                attributes.push((attribute, Attribute::True));
                continue;
            }
            let quote = source
                .as_bytes()
                .get(pos + 1)
                .copied()
                .filter(|b| matches!(b, b'"' | b'\''));
            let Some(quote) = quote else {
                return Err((format!("the value of `{attribute}` needs quotes"), offset(pos)));
            };
            let value_start = pos + 2;
            let value_end = attribute_end(source, value_start, quote)
                .ok_or_else(|| (format!("the value of `{attribute}` is never closed"), offset(pos)))?;
            let value = &source[value_start..value_end];
            attributes.push((
                attribute,
                if expression {
                    Attribute::Expr(value)
                } else {
                    Attribute::Text(value)
                },
            ));
            pos = value_end + 1;
        };

        self.flush(begin);
        self.tokens.push(Token::Component {
            name,
            attributes,
            closed,
            at,
        });
        self.pos = pos;
        self.text_start = pos;
        Ok(true)
    }

    /// `@verbatim .. @endverbatim`: text kept as it is, such as a client-side template's `{{ }}`.
    fn verbatim(&mut self, begin: usize, end: usize) -> Result<bool, Fail> {
        const CLOSE: &str = "@endverbatim";
        let close = find_str(self.source, end, CLOSE).ok_or_else(|| {
            (
                "`@verbatim` is never closed with `@endverbatim`".to_owned(),
                offset(begin),
            )
        })?;
        self.finish(begin, end);
        self.finish(close, close + CLOSE.len());
        Ok(true)
    }

    /// Reads a directive at `@`. Returns `false` when the `@` is just text, as in an email address.
    fn directive(&mut self) -> Result<bool, Fail> {
        let source = self.source;
        let begin = self.pos;
        let rest = &source[begin..];

        if rest.starts_with("@@") {
            self.flush(begin + 1);
            self.pos = begin + 2;
            self.text_start = self.pos;
            return Ok(true);
        }
        if rest.starts_with("@{{") {
            self.flush(begin);
            self.text_start = begin + 1;
            self.pos = begin + 3;
            return Ok(true);
        }
        // Text such as an email address, unless the word before is the end of a directive...
        if begin > self.text_start
            && source[..begin]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            return Ok(false);
        }

        let word_len = rest[1..].bytes().take_while(u8::is_ascii_alphabetic).count();
        let word = &rest[1..=word_len];
        if rest[1 + word_len..]
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Ok(false);
        }
        let at = offset(begin);
        if word == "verbatim" {
            return self.verbatim(begin, begin + 1 + word_len);
        }
        let Some(mut keyword) = Keyword::named(word) else {
            return Ok(false);
        };

        let mut pos = begin + 1 + word_len;
        if keyword == Keyword::Else {
            let after = source[pos..].trim_start_matches([' ', '\t']);
            if after.starts_with("if") && after[2..].starts_with([' ', '\t', '(']) {
                keyword = Keyword::ElseIf;
                pos = source.len() - after.len() + 2;
            }
        }

        let optional_condition = matches!(keyword, Keyword::Break | Keyword::Continue)
            && source[pos..].trim_start_matches([' ', '\t']).starts_with('(');
        let argument = if keyword.takes_parentheses() || optional_condition {
            let after = source[pos..].trim_start_matches([' ', '\t']);
            if !after.starts_with('(') {
                let name = keyword.name();
                return Err((format!("`{name}` needs parentheses, as in `{name} (…)`"), at));
            }
            let open = source.len() - after.len();
            let close = scan(source, open + 1, ")")
                .ok_or_else(|| (format!("the `(` after `{}` is never closed", keyword.name()), at))?;
            pos = close + 1;
            &source[open + 1..close]
        } else if keyword == Keyword::Let {
            let end = scan(source, pos, "\n").unwrap_or(source.len());
            let argument = &source[pos..end];
            pos = end;
            argument.trim().trim_end_matches(';')
        } else {
            ""
        };

        self.finish(begin, pos);
        self.tokens.push(Token::Directive(keyword, argument, at));
        Ok(true)
    }
}

/// Finds `needle` from `start`. Built on `memchr` because `str::find` sets up a substring
/// searcher on every call, which costs more than searching a short comment.
fn find_str(source: &str, start: usize, needle: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut at = start;
    while let Some(offset) = memchr(needle.as_bytes()[0], &bytes[at..]) {
        at += offset;
        if bytes[at..].starts_with(needle.as_bytes()) {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// The closing quote of an attribute value from `start`, skipping over `{{ }}`.
fn attribute_end(source: &str, start: usize, quote: u8) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == quote {
            return Some(i);
        }
        if bytes[i..].starts_with(b"{{") {
            i = scan(source, i + 2, "}}")? + 2;
        } else {
            i += 1;
        }
    }
    None
}

/// When `rest` opens a tag, the mode for reading it.
fn tag_start(rest: &str) -> Option<Mode> {
    let bytes = rest.as_bytes();
    match bytes.get(1)? {
        b'/' if bytes.get(2).is_some_and(u8::is_ascii_alphabetic) => Some(Mode::Tag { quote: 0, raw: None }),
        b if b.is_ascii_alphabetic() => {
            let name_len = bytes[1..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'-')
                .count();
            let name = &rest[1..=name_len];
            let raw = if name.eq_ignore_ascii_case("script") {
                Some("</script")
            } else if name.eq_ignore_ascii_case("style") {
                Some("</style")
            } else {
                None
            };
            Some(Mode::Tag { quote: 0, raw })
        }
        _ => None,
    }
}

/// When `text` ends with ` name="`, the whitespace before the name and the name.
fn attribute_before(text: &str, quote: u8) -> Option<(&str, &str)> {
    let before = text.strip_suffix(char::from(quote))?.strip_suffix('=')?;
    let is_name = |c: char| !c.is_whitespace() && !matches!(c, '"' | '\'' | '<' | '>' | '/' | '=');
    let name_start = before.trim_end_matches(is_name).len();
    let name = &before[name_start..];
    let spaced = &before[..name_start];
    let prefix = &spaced[spaced.trim_end().len()..];
    (!name.is_empty() && !prefix.is_empty()).then_some((prefix, name))
}

/// Finds `close` after `start`, skipping over strings and anything inside brackets.
fn scan(source: &str, start: usize, close: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let first = close.as_bytes()[0];
    let mut depth = 0_i32;
    let mut quote = 0_u8;
    let mut i = start;

    while i < bytes.len() {
        let byte = bytes[i];
        if quote != 0 {
            if byte == b'\\' {
                i += 1;
            } else if byte == quote {
                quote = 0;
            }
        } else if depth == 0 && byte == first && source[i..].starts_with(close) {
            return Some(i);
        } else {
            match byte {
                b'\'' | b'"' => quote = byte,
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                _ => {}
            }
        }
        i += 1;
    }
    None
}

struct Builder<'s, 'e> {
    tokens: std::vec::IntoIter<Token<'s>>,
    scope: Scope<'s, 'e>,
    blocks: Vec<Block>,
    extends: Option<(Expr, u32)>,
    props: Option<Props>,
    block_depth: usize,
    /// How many `@for`s the current position is inside, in this template's own markup:
    /// components and pushes start again at 0, since they render elsewhere.
    loop_depth: usize,
    nesting: usize,
}

type Body<'s> = (Vec<Node>, Option<(Keyword, &'s str, u32)>);

impl<'s> Builder<'s, '_> {
    fn expr(&mut self, source: &'s str, at: u32) -> Result<Expr, Fail> {
        expr::parse(source, &mut self.scope).map_err(|message| (message, at))
    }

    fn line(&self, at: u32) -> u32 {
        line_at(self.scope.template, at)
    }

    /// Reads nodes until one of the `ends` directives, which it returns.
    fn block(&mut self, open: Option<(Keyword, u32)>, ends: &[Keyword]) -> Result<Body<'s>, Fail> {
        if let Some((_, at)) = open
            && self.nesting >= MAX_NESTING
        {
            return Err((
                format!("directives and components nest more than {MAX_NESTING} deep here"),
                at,
            ));
        }
        self.nesting += 1;
        let result = self.nodes(open, ends);
        self.nesting -= 1;
        result
    }

    fn nodes(&mut self, open: Option<(Keyword, u32)>, ends: &[Keyword]) -> Result<Body<'s>, Fail> {
        let base = self.scope.locals.len();
        let mut nodes = Vec::new();

        let end = loop {
            let Some(token) = self.tokens.next() else {
                if let Some((keyword, at)) = open {
                    let message = if keyword == Keyword::EndComponent {
                        "a component's tag is never closed with its closing tag".to_owned()
                    } else {
                        format!("`{}` is never closed with `{}`", keyword.name(), keyword.closer())
                    };
                    return Err((message, at));
                }
                break None;
            };

            match token {
                Token::Text(text) => nodes.push(Node::Text(text)),
                Token::Print(source, at, in_attribute) => {
                    let expr = self.expr(source, at)?;
                    nodes.push(if in_attribute {
                        Node::PrintInAttribute(expr, at)
                    } else {
                        Node::Print(expr, at)
                    });
                }
                Token::Attr {
                    prefix,
                    name,
                    source,
                    at,
                } => {
                    let attribute = name.get(self.scope.template);
                    let keeps_booleans = attribute.starts_with("aria-") || attribute.starts_with("data-");
                    nodes.push(Node::Attr {
                        prefix,
                        name,
                        keeps_booleans,
                        value: self.expr(source, at)?,
                        at,
                    });
                }
                Token::Component {
                    name,
                    attributes,
                    closed,
                    at,
                } => nodes.push(self.component(name, attributes, closed, at)?),
                Token::Directive(keyword, argument, at) => match keyword {
                    Keyword::If => nodes.push(self.if_block(argument, at, false)?),
                    Keyword::Unless => nodes.push(self.if_block(argument, at, true)?),
                    Keyword::Break | Keyword::Continue => nodes.push(self.loop_control(keyword, argument, at)?),
                    Keyword::Push => nodes.push(self.push(argument, at, false)?),
                    Keyword::Prepend => nodes.push(self.push(argument, at, true)?),
                    Keyword::Once => {
                        let body = self.block(Some((Keyword::Once, at)), &[Keyword::EndOnce])?.0;
                        nodes.push(Node::Once { body, at });
                    }
                    Keyword::Props => {
                        if open.is_some() || self.block_depth > 0 || self.props.is_some() {
                            return Err(("`@props` goes once at the top of a component".into(), at));
                        }
                        self.props = Some(self.props(argument, at)?);
                    }
                    Keyword::Stack => {
                        let name = self.name(argument, at, "@stack")?;
                        nodes.push(Node::Stack(name));
                    }
                    Keyword::Block => nodes.push(self.block_definition(argument, at)?),
                    Keyword::Include => nodes.push(self.include(argument, at)?),
                    Keyword::Parent if self.block_depth > 0 => nodes.push(Node::Parent),
                    Keyword::Parent => return Err(("`@parent` only works inside a `@block`".into(), at)),
                    Keyword::Extends => {
                        if open.is_some() || self.block_depth > 0 {
                            return Err(("`@extends` goes at the top of a template".into(), at));
                        }
                        if self.extends.is_some() {
                            return Err(("a template can only `@extends` one other".into(), at));
                        }
                        self.extends = Some((self.expr(argument, at)?, at));
                    }
                    Keyword::For => nodes.push(self.for_block(argument, at)?),
                    Keyword::Switch => nodes.push(self.switch_block(argument, at)?),
                    Keyword::Let => nodes.push(self.let_node(argument, at)?),
                    _ if ends.contains(&keyword) => break Some((keyword, argument, at)),
                    _ => {
                        let message = match open {
                            Some((opened, opened_at)) => format!(
                                "`{}` doesn't close the `{}` from line {}",
                                keyword.name(),
                                opened.name(),
                                self.line(opened_at)
                            ),
                            None => format!("`{}` has no `{}` to belong to", keyword.name(), keyword.opener()),
                        };
                        return Err((message, at));
                    }
                },
            }
        };

        self.scope.locals.truncate(base);
        Ok((nodes, end))
    }

    fn loop_control(&mut self, keyword: Keyword, argument: &'s str, at: u32) -> Result<Node, Fail> {
        if self.loop_depth == 0 {
            return Err((format!("`{}` only works inside a `@for`", keyword.name()), at));
        }
        let condition = if argument.trim().is_empty() {
            None
        } else {
            Some(self.expr(argument, at)?)
        };
        Ok(if keyword == Keyword::Break {
            Node::Break(condition, at)
        } else {
            Node::Continue(condition, at)
        })
    }

    fn let_node(&mut self, argument: &'s str, at: u32) -> Result<Node, Fail> {
        let (name, value) = let_parts(argument).ok_or_else(|| {
            (
                "`@let` needs a name and a value, as in `@let name = value`".to_owned(),
                at,
            )
        })?;
        let value = self.expr(value, at)?;
        self.scope.locals.push(name);
        Ok(Node::Let(value, at))
    }

    /// The string literal that names a block or a stack.
    fn name(&mut self, argument: &'s str, at: u32, directive: &str) -> Result<Box<str>, Fail> {
        match self.expr(argument, at)? {
            Expr::Str(name) => Ok(name.get(self.scope.template).into()),
            _ => Err((
                format!("a `{directive}` is named with a string, as in `{directive} ('name')`"),
                at,
            )),
        }
    }

    /// Runs `read` with no `@for` around it, for bodies that render somewhere else.
    fn apart<R>(&mut self, read: impl FnOnce(&mut Self) -> R) -> R {
        let loop_depth = std::mem::take(&mut self.loop_depth);
        let result = read(self);
        self.loop_depth = loop_depth;
        result
    }

    fn push(&mut self, argument: &'s str, at: u32, prepend: bool) -> Result<Node, Fail> {
        let (open, end) = if prepend {
            (Keyword::Prepend, Keyword::EndPrepend)
        } else {
            (Keyword::Push, Keyword::EndPush)
        };
        let name = self.name(argument, at, open.name())?;
        let body = self.apart(|builder| builder.block(Some((open, at)), &[end]))?.0;
        Ok(Node::Push { name, body, prepend })
    }

    /// `@props ({ name: null, type: 'text' })`, or `@props (['name', 'type'])` when none has a
    /// default.
    fn props(&mut self, argument: &'s str, at: u32) -> Result<Props, Fail> {
        let template = self.scope.template;
        let names = match self.expr(argument, at)? {
            Expr::Object(pairs) => pairs,
            Expr::Lit(literal) => match *literal {
                serde_json::Value::Object(map) => map
                    .into_iter()
                    .map(|(name, value)| (name.into(), Expr::Lit(Box::new(value))))
                    .collect(),
                serde_json::Value::Array(names) if names.iter().all(serde_json::Value::is_string) => names
                    .into_iter()
                    .filter_map(|name| name.as_str().map(|name| (name.into(), Expr::Null)))
                    .collect(),
                _ => return Err(props_shape(at)),
            },
            Expr::Array(names) => names
                .into_iter()
                .map(|name| match name {
                    Expr::Str(name) => Ok((name.get(template).into(), Expr::Null)),
                    _ => Err(props_shape(at)),
                })
                .collect::<Result<_, _>>()?,
            _ => return Err(props_shape(at)),
        };
        Ok(Props { names, at })
    }

    fn block_definition(&mut self, argument: &'s str, at: u32) -> Result<Node, Fail> {
        let name = self.name(argument, at, "@block")?;
        if self.blocks.iter().any(|block| block.name == name) {
            return Err((format!("there's already a block named `{name}` in this template"), at));
        }

        // A block renders in place of another template's block, where this one's locals don't exist...
        let locals = std::mem::take(&mut self.scope.locals);
        self.block_depth += 1;
        let body = self.apart(|builder| builder.block(Some((Keyword::Block, at)), &[Keyword::EndBlock]));
        self.block_depth -= 1;
        self.scope.locals = locals;

        self.blocks.push(Block { name, body: body?.0 });
        Ok(Node::Block(self.blocks.len() - 1))
    }

    fn include(&mut self, argument: &'s str, at: u32) -> Result<Node, Fail> {
        let mut parts = expr::parse_list(argument, &mut self.scope)
            .map_err(|message| (message, at))?
            .into_iter();
        let (Some(name), with, None) = (parts.next(), parts.next(), parts.next()) else {
            return Err((
                "`@include` takes a name and an optional object, as in `@include ('name', { key: value })`".into(),
                at,
            ));
        };

        let mut locals: Vec<(Box<str>, usize)> = Vec::new();
        for (slot, local) in self.scope.locals.iter().enumerate() {
            locals.retain(|(name, _)| &**name != *local);
            locals.push(((*local).into(), slot));
        }
        Ok(Node::Include { name, with, locals, at })
    }

    fn component(
        &mut self,
        name: &'s str,
        attributes: Vec<(&'s str, Attribute<'s>)>,
        closed: bool,
        at: u32,
    ) -> Result<Node, Fail> {
        let template = self.scope.template;
        let mut values = Vec::with_capacity(attributes.len());
        for (attribute, value) in attributes {
            let value = match value {
                Attribute::True => Expr::Bool(true),
                Attribute::Expr(source) => self.expr(source, at)?,
                Attribute::Text(text) => self.interpolated(text, at)?,
            };
            values.push((Span::of(template, attribute), value));
        }

        let body = if closed {
            Vec::new()
        } else {
            let (body, end) =
                self.apart(|builder| builder.block(Some((Keyword::EndComponent, at)), &[Keyword::EndComponent]))?;
            if let Some((_, closing, closing_at)) = end
                && closing != name
            {
                return Err((
                    format!("`</x-{closing}>` doesn't close the `<x-{name}>` before it"),
                    closing_at,
                ));
            }
            body
        };

        if name == "slot" || name.starts_with("slot:") {
            return self.slot(name, &values, body, at);
        }

        let mut slots = Vec::new();
        let mut rest = Vec::with_capacity(body.len());
        for node in body {
            match node {
                Node::Slot { name: slot, body, at } => {
                    if &*slot == "slot" || slots.iter().any(|(name, _)| *name == slot) {
                        return Err((format!("`<x-{name}>` already has a slot named `{slot}`"), at));
                    }
                    slots.push((slot, body));
                }
                node => rest.push(node),
            }
        }

        Ok(Node::Component {
            name: format!("components.{name}").into(),
            attributes: values,
            slots,
            body: rest,
            at,
        })
    }

    /// `<x-slot:title>` or `<x-slot name="title">`, which its component takes out of its body.
    fn slot(&self, tag: &str, attributes: &[(Span, Expr)], body: Vec<Node>, at: u32) -> Result<Node, Fail> {
        let template = self.scope.template;
        let named = |attribute: &(Span, Expr)| attribute.0.get(template) == "name";
        let name = match tag.strip_prefix("slot:") {
            Some(name) if attributes.is_empty() => name,
            None if attributes.len() == 1 && named(&attributes[0]) => match &attributes[0].1 {
                Expr::Str(name) => name.get(template),
                _ => {
                    return Err((
                        "a slot's `name` is plain text, as in `<x-slot name=\"title\">`".into(),
                        at,
                    ));
                }
            },
            _ => {
                return Err((
                    "a slot takes its name and nothing else, as in `<x-slot:title>` or `<x-slot name=\"title\">`"
                        .into(),
                    at,
                ));
            }
        };
        let valid = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Err((
                format!("`{name}` can't name a slot: use letters, digits, and `_`, as a variable's name does"),
                at,
            ));
        }
        Ok(Node::Slot {
            name: name.into(),
            body,
            at,
        })
    }

    /// An attribute's text with `{{ }}` in it, joined into one string.
    fn interpolated(&mut self, text: &'s str, at: u32) -> Result<Expr, Fail> {
        let template = self.scope.template;
        let mut parts = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find("{{") {
            if open > 0 {
                parts.push(Expr::Str(Span::of(template, &rest[..open])));
            }
            let close = scan(rest, open + 2, "}}").ok_or_else(|| ("`{{` is never closed with `}}`".to_owned(), at))?;
            parts.push(self.expr(rest[open + 2..close].trim(), at)?);
            rest = &rest[close + 2..];
        }
        if !rest.is_empty() || parts.is_empty() {
            parts.push(Expr::Str(Span::of(template, rest)));
        }
        Ok(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Expr::Concat(parts)
        })
    }

    fn if_block(&mut self, condition: &'s str, at: u32, unless: bool) -> Result<Node, Fail> {
        if unless {
            let open = Some((Keyword::Unless, at));
            let condition = Expr::Not(Box::new(self.expr(condition, at)?));
            let (body, end) = self.block(open, &[Keyword::Else, Keyword::EndUnless])?;
            let otherwise = match end {
                Some((Keyword::Else, _, _)) => self.block(open, &[Keyword::EndUnless])?.0,
                _ => Vec::new(),
            };
            return Ok(Node::If {
                branches: vec![(condition, at, body)],
                otherwise,
            });
        }

        let open = Some((Keyword::If, at));
        let mut branches = Vec::new();
        let mut condition = (self.expr(condition, at)?, at);

        loop {
            let (body, end) = self.block(open, &[Keyword::ElseIf, Keyword::Else, Keyword::EndIf])?;
            branches.push((condition.0, condition.1, body));
            match end {
                Some((Keyword::ElseIf, next, next_at)) => condition = (self.expr(next, next_at)?, next_at),
                Some((Keyword::Else, _, _)) => {
                    let otherwise = self.block(open, &[Keyword::EndIf])?.0;
                    return Ok(Node::If { branches, otherwise });
                }
                _ => {
                    return Ok(Node::If {
                        branches,
                        otherwise: Vec::new(),
                    });
                }
            }
        }
    }

    fn for_block(&mut self, head: &'s str, at: u32) -> Result<Node, Fail> {
        let (key, value, items) = expr::parse_for(head, &mut self.scope).map_err(|message| (message, at))?;
        let open = Some((Keyword::For, at));

        let base = self.scope.locals.len();
        let keyed = key.is_some();
        self.scope.locals.extend(key);
        self.scope.locals.push(value);
        self.scope.locals.push("loop");
        self.loop_depth += 1;
        let body = self.block(open, &[Keyword::Empty, Keyword::EndFor]);
        self.loop_depth -= 1;
        let (body, end) = body?;
        self.scope.locals.truncate(base);

        let empty = match end {
            Some((Keyword::Empty, _, _)) => self.block(open, &[Keyword::EndFor])?.0,
            _ => Vec::new(),
        };
        Ok(Node::For {
            keyed,
            items,
            body,
            empty,
            at,
        })
    }

    fn switch_block(&mut self, subject: &'s str, at: u32) -> Result<Node, Fail> {
        let subject = self.expr(subject, at)?;
        let open = Some((Keyword::Switch, at));
        let ends = [Keyword::Case, Keyword::Default, Keyword::EndSwitch];

        let (lead, mut end) = self.block(open, &ends)?;
        let template = self.scope.template;
        if lead
            .iter()
            .any(|node| !matches!(node, Node::Text(text) if text.get(template).trim().is_empty()))
        {
            return Err((
                "only `@case` and `@default` can go directly inside `@switch`".into(),
                at,
            ));
        }

        let mut cases = Vec::new();
        let mut default = Vec::new();
        loop {
            match end {
                Some((Keyword::Case, values, case_at)) => {
                    let values = expr::parse_list(values, &mut self.scope).map_err(|message| (message, case_at))?;
                    let (body, next) = self.block(open, &ends)?;
                    cases.push((values, body));
                    end = next;
                }
                Some((Keyword::Default, _, _)) => {
                    let (body, next) = self.block(open, &ends)?;
                    default = body;
                    end = next;
                }
                _ => break,
            }
        }

        Ok(Node::Switch {
            subject,
            cases,
            default,
            at,
        })
    }
}

fn props_shape(at: u32) -> Fail {
    (
        "`@props` takes an object of names and defaults, as in `@props ({ name: null, type: 'text' })`".into(),
        at,
    )
}

fn let_parts(argument: &str) -> Option<(&str, &str)> {
    let (name, value) = argument.split_once('=')?;
    let name = name.trim();
    let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    (valid && !value.starts_with('=')).then_some((name, value))
}

/// Where an `<x-slot>` sits anywhere but directly inside a component's tag.
fn stray_slot(nodes: &[Node]) -> Option<u32> {
    nodes.iter().find_map(|node| match node {
        Node::Slot { at, .. } => Some(*at),
        Node::If { branches, otherwise } => branches
            .iter()
            .find_map(|(_, _, body)| stray_slot(body))
            .or_else(|| stray_slot(otherwise)),
        Node::For { body, empty, .. } => stray_slot(body).or_else(|| stray_slot(empty)),
        Node::Switch { cases, default, .. } => cases
            .iter()
            .find_map(|(_, body)| stray_slot(body))
            .or_else(|| stray_slot(default)),
        Node::Push { body, .. } | Node::Once { body, .. } => stray_slot(body),
        Node::Component { slots, body, .. } => slots
            .iter()
            .find_map(|(_, body)| stray_slot(body))
            .or_else(|| stray_slot(body)),
        _ => None,
    })
}
