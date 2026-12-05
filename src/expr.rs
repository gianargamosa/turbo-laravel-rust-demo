use std::borrow::Cow;

use serde_json::{Map, Number, Value as Json};

use crate::parse::Span;

/// An expression, with its names resolved when the template is parsed: locals become slots and
/// functions become indexes, so rendering never looks them up by name.
#[derive(Debug)]
pub(crate) enum Expr {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    /// A constant list, object, or escaped string, boxed so every expression stays small.
    Lit(Box<Json>),
    /// A string literal without escapes, read from the template's source.
    Str(Span),
    Local(usize),
    Var(Span),
    /// `a.b.c` from a local or a variable, read straight through borrowed data.
    Path(Root, Box<[Span]>),
    Member(Box<Expr>, Span),
    Index(Box<Expr>, Box<Expr>),
    Call(usize, Vec<Expr>),
    Pipe(Box<Expr>, usize, Vec<Expr>),
    Method(Box<Expr>, Method, Vec<Expr>),
    Not(Box<Expr>),
    Neg(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Array(Vec<Expr>),
    Object(Vec<(Box<str>, Expr)>),
    /// An attribute's text and values, joined.
    Concat(Vec<Expr>),
}

#[derive(Debug)]
pub(crate) enum Root {
    Local(usize),
    Var(Span),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Coalesce,
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl Op {
    fn from_punct(punct: &str) -> Option<Self> {
        Some(match punct {
            "??" => Self::Coalesce,
            "||" => Self::Or,
            "&&" => Self::And,
            "==" => Self::Eq,
            "!=" => Self::Ne,
            "<" => Self::Lt,
            "<=" => Self::Le,
            ">" => Self::Gt,
            ">=" => Self::Ge,
            "+" => Self::Add,
            "-" => Self::Sub,
            "*" => Self::Mul,
            "/" => Self::Div,
            "%" => Self::Rem,
            _ => return None,
        })
    }

    const fn precedence(self) -> u8 {
        match self {
            Self::Coalesce => 1,
            Self::Or => 2,
            Self::And => 3,
            Self::Eq | Self::Ne => 4,
            Self::Lt | Self::Le | Self::Gt | Self::Ge => 5,
            Self::Add | Self::Sub => 6,
            Self::Mul | Self::Div | Self::Rem => 7,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    StartsWith,
    EndsWith,
    Includes,
    Trim,
    ToUpperCase,
    ToLowerCase,
    Split,
    Join,
    Slice,
}

impl Method {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "startsWith" => Self::StartsWith,
            "endsWith" => Self::EndsWith,
            "includes" => Self::Includes,
            "trim" => Self::Trim,
            "toUpperCase" => Self::ToUpperCase,
            "toLowerCase" => Self::ToLowerCase,
            "split" => Self::Split,
            "join" => Self::Join,
            "slice" => Self::Slice,
            _ => return None,
        })
    }

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::StartsWith => "startsWith",
            Self::EndsWith => "endsWith",
            Self::Includes => "includes",
            Self::Trim => "trim",
            Self::ToUpperCase => "toUpperCase",
            Self::ToLowerCase => "toLowerCase",
            Self::Split => "split",
            Self::Join => "join",
            Self::Slice => "slice",
        }
    }
}

/// The names in scope where an expression is parsed, and a token buffer reused by every
/// expression in the template.
pub(crate) struct Scope<'s, 'e> {
    pub(crate) template: &'s str,
    pub(crate) locals: Vec<&'s str>,
    functions: &'e crate::Names,
    tokens: Vec<Token<'s>>,
}

impl<'s, 'e> Scope<'s, 'e> {
    pub(crate) fn new(template: &'s str, functions: &'e crate::Names) -> Self {
        Self {
            template,
            locals: Vec::new(),
            functions,
            tokens: Vec::with_capacity(32),
        }
    }

    fn local(&self, name: &str) -> Option<usize> {
        self.locals.iter().rposition(|local| *local == name)
    }

    /// Tokenizes `source` into the shared buffer and runs `read` over it.
    fn read<R>(
        &mut self,
        source: &'s str,
        read: impl FnOnce(&mut Parser<'_, 's, 'e>) -> Result<R, String>,
    ) -> Result<R, String> {
        if source.trim().is_empty() {
            return Err("expected an expression".into());
        }
        let mut tokens = std::mem::take(&mut self.tokens);
        tokens.clear();
        let result = tokenize(source, &mut tokens).and_then(|()| {
            read(&mut Parser {
                tokens: &tokens,
                pos: 0,
                depth: 0,
                scope: self,
            })
        });
        self.tokens = tokens;
        result
    }
}

pub(crate) fn parse<'s>(source: &'s str, scope: &mut Scope<'s, '_>) -> Result<Expr, String> {
    if let Some(expr) = simple(source.trim(), scope) {
        return Ok(expr);
    }
    scope.read(source, |parser| {
        let expr = parser.pipe()?;
        parser.finish()?;
        Ok(expr)
    })
}

fn is_name(part: &str) -> bool {
    let bytes = part.as_bytes();
    bytes
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_' || *b == b'$')
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'$')
}

/// Reads `name`, `a.b.c`, or a string without escapes, without tokenizing, since most
/// expressions in a template are just that. Anything else returns `None` for the full parser.
fn simple(source: &str, scope: &Scope<'_, '_>) -> Option<Expr> {
    if let [quote @ (b'\'' | b'"'), body @ .., last] = source.as_bytes() {
        return (last == quote && !body.iter().any(|b| b == quote || *b == b'\\'))
            .then(|| Expr::Str(Span::of(scope.template, &source[1..source.len() - 1])));
    }

    let mut parts = source.split('.');
    let root = parts.next()?;
    if !is_name(root) || matches!(root, "true" | "false" | "null" | "undefined") || !parts.all(is_name) {
        return None;
    }
    let mut keys = Vec::with_capacity(memchr::memchr_iter(b'.', source.as_bytes()).count());
    keys.extend(source.split('.').skip(1).map(|key| Span::of(scope.template, key)));
    let keys = keys.into_boxed_slice();

    let root = match scope.local(root) {
        Some(slot) => Root::Local(slot),
        None => Root::Var(Span::of(scope.template, root)),
    };
    Some(match (root, keys.is_empty()) {
        (Root::Local(slot), true) => Expr::Local(slot),
        (Root::Var(name), true) => Expr::Var(name),
        (root, false) => Expr::Path(root, keys),
    })
}

/// A comma-separated list, as in `@case ('pending', 'streaming')`.
pub(crate) fn parse_list<'s>(source: &'s str, scope: &mut Scope<'s, '_>) -> Result<Vec<Expr>, String> {
    if let Some(expr) = simple(source.trim(), scope) {
        return Ok(vec![expr]);
    }
    scope.read(source, |parser| {
        let mut items = vec![parser.pipe()?];
        while parser.eat(",") {
            items.push(parser.pipe()?);
        }
        parser.finish()?;
        Ok(items)
    })
}

/// `item of items` or `key, value of items`.
/// A `@for` head: its key name, its item name, and the items.
pub(crate) type ForHead<'s> = (Option<&'s str>, &'s str, Expr);

pub(crate) fn parse_for<'s>(source: &'s str, scope: &mut Scope<'s, '_>) -> Result<ForHead<'s>, String> {
    if let Some((names, items)) = source.split_once(" of ") {
        let (key, value) = match names.split_once(',') {
            Some((key, value)) => (Some(key.trim()), value.trim()),
            None => (None, names.trim()),
        };
        if is_name(value) && key.is_none_or(is_name) {
            return Ok((key, value, parse(items, scope)?));
        }
    }
    scope.read(source, |parser| {
        let first = parser.ident()?;
        let (key, value) = if parser.eat(",") {
            (Some(first), parser.ident()?)
        } else {
            (None, first)
        };
        match parser.tokens.get(parser.pos) {
            Some(Token::Ident("of")) => parser.pos += 1,
            _ => return Err("expected `of`, as in `@for (item of items)`".into()),
        }
        let items = parser.pipe()?;
        parser.finish()?;
        Ok((key, value, items))
    })
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Token<'s> {
    Num(Number),
    Str(Cow<'s, str>),
    Ident(&'s str),
    Punct(&'static str),
}

fn describe(token: &Token<'_>) -> String {
    match token {
        Token::Num(number) => format!("`{number}`"),
        Token::Str(text) => format!("'{text}'"),
        Token::Ident(name) => format!("`{name}`"),
        Token::Punct(punct) => format!("`{punct}`"),
    }
}

fn tokenize<'s>(source: &'s str, tokens: &mut Vec<Token<'s>>) -> Result<(), String> {
    let bytes = source.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let byte = bytes[i];
        if byte.is_ascii_whitespace() {
            i += 1;
        } else if byte.is_ascii_digit() {
            let start = i;
            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            let float = bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
            if float {
                i += 1;
                while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
            }
            let text = &source[start..i];
            let number = if float {
                text.parse().ok().and_then(Number::from_f64)
            } else {
                text.parse::<i64>().ok().map(Number::from)
            };
            tokens.push(Token::Num(
                number.ok_or_else(|| format!("`{text}` isn't a number this can hold"))?,
            ));
        } else if byte == b'\'' || byte == b'"' {
            let body = &source[i + 1..];
            let close = body
                .bytes()
                .position(|b| b == byte || b == b'\\')
                .ok_or("a string is never closed")?;
            if body.as_bytes()[close] == byte {
                tokens.push(Token::Str(Cow::Borrowed(&body[..close])));
                i += close + 2;
                continue;
            }

            let quote = char::from(byte);
            let mut text = String::new();
            let mut chars = body.char_indices();
            let mut end = None;
            while let Some((offset, c)) = chars.next() {
                match c {
                    '\\' => match chars.next() {
                        Some((_, 'n')) => text.push('\n'),
                        Some((_, 't')) => text.push('\t'),
                        Some((_, escaped)) => text.push(escaped),
                        None => break,
                    },
                    c if c == quote => {
                        end = Some(i + 1 + offset + 1);
                        break;
                    }
                    c => text.push(c),
                }
            }
            i = end.ok_or("a string is never closed")?;
            tokens.push(Token::Str(Cow::Owned(text)));
        } else if byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$' {
            let start = i;
            while bytes
                .get(i)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'$')
            {
                i += 1;
            }
            tokens.push(Token::Ident(&source[start..i]));
        } else {
            let (punct, len) = punct(bytes, i).ok_or_else(|| {
                let c = source[i..].chars().next().unwrap_or_default();
                format!("unexpected `{c}`")
            })?;
            i += len;
            tokens.push(Token::Punct(punct));
        }
    }

    Ok(())
}

/// The operator or bracket at `i`, and its length. `===`, `!==`, and `?.` read as `==`, `!=`,
/// and `.`, since every missing value is already `null`.
fn punct(bytes: &[u8], i: usize) -> Option<(&'static str, usize)> {
    let next = bytes.get(i + 1).copied();
    Some(match (bytes[i], next) {
        (b'=', Some(b'=')) if bytes.get(i + 2) == Some(&b'=') => ("==", 3),
        (b'!', Some(b'=')) if bytes.get(i + 2) == Some(&b'=') => ("!=", 3),
        (b'?', Some(b'.')) => (".", 2),
        (b'?', Some(b'?')) => ("??", 2),
        (b'=', Some(b'=')) => ("==", 2),
        (b'!', Some(b'=')) => ("!=", 2),
        (b'<', Some(b'=')) => ("<=", 2),
        (b'>', Some(b'=')) => (">=", 2),
        (b'&', Some(b'&')) => ("&&", 2),
        (b'|', Some(b'|')) => ("||", 2),
        (b'+', _) => ("+", 1),
        (b'-', _) => ("-", 1),
        (b'*', _) => ("*", 1),
        (b'/', _) => ("/", 1),
        (b'%', _) => ("%", 1),
        (b'<', _) => ("<", 1),
        (b'>', _) => (">", 1),
        (b'!', _) => ("!", 1),
        (b'?', _) => ("?", 1),
        (b':', _) => (":", 1),
        (b'.', _) => (".", 1),
        (b',', _) => (",", 1),
        (b'(', _) => ("(", 1),
        (b')', _) => (")", 1),
        (b'[', _) => ("[", 1),
        (b']', _) => ("]", 1),
        (b'{', _) => ("{", 1),
        (b'}', _) => ("}", 1),
        (b'|', _) => ("|", 1),
        _ => return None,
    })
}

/// How deeply an expression may nest, as in `((a))` or `!!a`, which keeps a hostile template
/// from overflowing the stack.
const MAX_DEPTH: usize = 64;

pub(crate) struct Parser<'p, 's, 'e> {
    tokens: &'p [Token<'s>],
    pos: usize,
    depth: usize,
    scope: &'p Scope<'s, 'e>,
}

impl<'s> Parser<'_, 's, '_> {
    fn is(&self, punct: &str) -> bool {
        matches!(self.tokens.get(self.pos), Some(Token::Punct(p)) if *p == punct)
    }

    fn eat(&mut self, punct: &str) -> bool {
        let found = self.is(punct);
        if found {
            self.pos += 1;
        }
        found
    }

    fn found(&self) -> String {
        self.tokens
            .get(self.pos)
            .map_or_else(|| "at the end".into(), |token| format!("but found {}", describe(token)))
    }

    fn expect(&mut self, punct: &str) -> Result<(), String> {
        if self.eat(punct) {
            Ok(())
        } else {
            Err(format!("expected `{punct}` {}", self.found()))
        }
    }

    fn ident(&mut self) -> Result<&'s str, String> {
        match self.tokens.get(self.pos) {
            Some(Token::Ident(name)) => {
                let name = *name;
                self.pos += 1;
                Ok(name)
            }
            _ => Err(format!("expected a name {}", self.found())),
        }
    }

    fn finish(&self) -> Result<(), String> {
        match self.tokens.get(self.pos) {
            Some(token) => Err(format!("unexpected {}", describe(token))),
            None => Ok(()),
        }
    }

    fn function(&self, name: &str) -> Result<usize, String> {
        self.scope
            .functions
            .get(name)
            .copied()
            .ok_or_else(|| format!("there's no function or pipe named `{name}`"))
    }

    fn pipe(&mut self) -> Result<Expr, String> {
        let mut expr = self.ternary()?;
        while self.eat("|") {
            let name = self.ident()?;
            let function = self.function(name)?;
            let mut args = Vec::new();
            while self.eat(":") {
                args.push(self.binary(1)?);
            }
            expr = Expr::Pipe(Box::new(expr), function, args);
        }
        Ok(expr)
    }

    fn ternary(&mut self) -> Result<Expr, String> {
        let condition = self.binary(1)?;
        if !self.eat("?") {
            return Ok(condition);
        }
        let then = self.ternary()?;
        self.expect(":")?;
        let otherwise = self.ternary()?;
        Ok(Expr::Ternary(Box::new(condition), Box::new(then), Box::new(otherwise)))
    }

    fn binary(&mut self, min: u8) -> Result<Expr, String> {
        let mut lhs = self.unary()?;
        while let Some(Token::Punct(punct)) = self.tokens.get(self.pos)
            && let Some(op) = Op::from_punct(punct)
            && op.precedence() >= min
        {
            self.pos += 1;
            let rhs = self.binary(op.precedence() + 1)?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.depth >= MAX_DEPTH {
            return Err("this expression nests too deeply".into());
        }
        self.depth += 1;
        let expr = self.unary_inner();
        self.depth -= 1;
        expr
    }

    fn unary_inner(&mut self) -> Result<Expr, String> {
        if self.eat("!") {
            return Ok(Expr::Not(Box::new(self.unary()?)));
        }
        if self.eat("-") {
            return Ok(match self.unary()? {
                Expr::Int(int) => Expr::Int(-int),
                Expr::Float(float) => Expr::Float(-float),
                operand => Expr::Neg(Box::new(operand)),
            });
        }
        let primary = self.primary()?;
        self.postfix(primary)
    }

    fn postfix(&mut self, mut expr: Expr) -> Result<Expr, String> {
        loop {
            if let Expr::Local(_) | Expr::Var(_) = expr
                && let Some(keys) = self.path_keys()
            {
                expr = match expr {
                    Expr::Local(slot) => Expr::Path(Root::Local(slot), keys),
                    Expr::Var(name) => Expr::Path(Root::Var(name), keys),
                    other => other,
                };
                continue;
            }
            if self.eat(".") {
                let name = self.ident()?;
                if self.eat("(") {
                    let method = Method::named(name).ok_or_else(|| format!("there's no method named `{name}`"))?;
                    expr = Expr::Method(Box::new(expr), method, self.items(")")?);
                } else {
                    expr = member(expr, self.span(name));
                }
            } else if self.eat("[") {
                let key = self.pipe()?;
                self.expect("]")?;
                expr = Expr::Index(Box::new(expr), Box::new(key));
            } else {
                return Ok(expr);
            }
        }
    }

    fn items(&mut self, close: &str) -> Result<Vec<Expr>, String> {
        let mut items = Vec::new();
        while !self.eat(close) {
            items.push(self.pipe()?);
            if !self.eat(",") {
                self.expect(close)?;
                break;
            }
        }
        Ok(items)
    }

    /// Reads `.a.b.c` after a variable in one go, so the path is allocated once.
    fn path_keys(&mut self) -> Option<Box<[Span]>> {
        let is_key = |at: usize| {
            matches!(self.tokens.get(at), Some(Token::Punct(".")))
                && matches!(self.tokens.get(at + 1), Some(Token::Ident(_)))
                && !matches!(self.tokens.get(at + 2), Some(Token::Punct("(")))
        };
        let count = (0..self.tokens.len())
            .take_while(|step| is_key(self.pos + step * 2))
            .count();
        if count == 0 {
            return None;
        }
        let keys = (0..count)
            .map(|step| match self.tokens[self.pos + step * 2 + 1] {
                Token::Ident(name) => self.span(name),
                _ => unreachable!("checked to be a name"),
            })
            .collect();
        self.pos += count * 2;
        Some(keys)
    }

    fn span(&self, part: &str) -> Span {
        Span::of(self.scope.template, part)
    }

    fn variable(&self, name: &'s str) -> Expr {
        self.scope
            .local(name)
            .map_or_else(|| Expr::Var(self.span(name)), Expr::Local)
    }

    fn is_constant(expr: &Expr) -> bool {
        matches!(
            expr,
            Expr::Null | Expr::Bool(_) | Expr::Int(_) | Expr::Float(_) | Expr::Lit(_) | Expr::Str(_)
        )
    }

    fn literal(&self, expr: Expr) -> Json {
        match expr {
            Expr::Bool(value) => Json::Bool(value),
            Expr::Int(int) => Json::from(int),
            Expr::Float(float) => Number::from_f64(float).map_or(Json::Null, Json::Number),
            Expr::Lit(json) => *json,
            Expr::Str(span) => Json::String(span.get(self.scope.template).to_owned()),
            _ => Json::Null,
        }
    }

    fn primary(&mut self) -> Result<Expr, String> {
        let Some(token) = self.tokens.get(self.pos).cloned() else {
            return Err("expected a value at the end".into());
        };
        self.pos += 1;

        Ok(match token {
            Token::Num(number) => number
                .as_i64()
                .map_or_else(|| Expr::Float(number.as_f64().unwrap_or_default()), Expr::Int),
            Token::Str(Cow::Borrowed(text)) => Expr::Str(self.span(text)),
            Token::Str(Cow::Owned(text)) => Expr::Lit(Box::new(Json::String(text))),
            Token::Ident(name) => match name {
                "true" => Expr::Bool(true),
                "false" => Expr::Bool(false),
                "null" | "undefined" => Expr::Null,
                _ if self.eat("(") => {
                    let function = self.function(name)?;
                    Expr::Call(function, self.items(")")?)
                }
                _ => self.variable(name),
            },
            Token::Punct("(") => {
                let expr = self.pipe()?;
                self.expect(")")?;
                expr
            }
            Token::Punct("[") => {
                let items = self.items("]")?;
                if items.iter().all(Self::is_constant) {
                    Expr::Lit(Box::new(Json::Array(
                        items.into_iter().map(|item| self.literal(item)).collect(),
                    )))
                } else {
                    Expr::Array(items)
                }
            }
            Token::Punct("{") => self.object()?,
            token @ Token::Punct(_) => {
                self.pos -= 1;
                return Err(format!("expected a value but found {}", describe(&token)));
            }
        })
    }

    fn object(&mut self) -> Result<Expr, String> {
        let mut pairs: Vec<(Box<str>, Expr)> = Vec::new();
        while !self.eat("}") {
            let (key, shorthand) = match self.tokens.get(self.pos).cloned() {
                Some(Token::Ident(key)) => (key.to_owned(), Some(key)),
                Some(Token::Str(key)) => (key.into_owned(), None),
                Some(Token::Num(number)) => (number.to_string(), None),
                _ => return Err(format!("expected a key {}", self.found())),
            };
            self.pos += 1;
            let value = match shorthand {
                _ if self.eat(":") => self.pipe()?,
                Some(name) => self.variable(name),
                None => return Err(format!("expected `:` after the key {}", self.found())),
            };
            pairs.push((key.into(), value));
            if !self.eat(",") {
                self.expect("}")?;
                break;
            }
        }

        if pairs.iter().all(|(_, value)| Self::is_constant(value)) {
            let map: Map<String, Json> = pairs
                .into_iter()
                .map(|(key, value)| (key.into(), self.literal(value)))
                .collect();
            return Ok(Expr::Lit(Box::new(Json::Object(map))));
        }
        Ok(Expr::Object(pairs))
    }
}

fn member(target: Expr, key: Span) -> Expr {
    match target {
        Expr::Local(slot) => Expr::Path(Root::Local(slot), Box::new([key])),
        Expr::Var(name) => Expr::Path(Root::Var(name), Box::new([key])),
        Expr::Path(root, keys) => {
            let mut keys = keys.into_vec();
            keys.push(key);
            Expr::Path(root, keys.into_boxed_slice())
        }
        target => Expr::Member(Box::new(target), key),
    }
}
