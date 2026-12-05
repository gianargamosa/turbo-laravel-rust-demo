//! A minimal, fast HTML template engine.
//!
//! ```html
//! @if (user)
//!   <p>Hello, {{ user.name }}</p>
//! @else
//!   <a href="/login">Log in</a>
//! @endif
//!
//! @for (post of posts)
//!   <article class="{{ classes('post', { featured: post.featured }) }}" aria-current="{{ loop.first }}">
//!     {{ post.title | upper }}
//!   </article>
//! @empty
//!   <p>No posts yet.</p>
//! @endfor
//! ```
//!
//! Templates are parsed once into a tree whose names are already resolved: locals become slots
//! and functions become indexes. Rendering reads the view's JSON data in place, without
//! converting it, and writes into one buffer sized from the template's previous render.

mod builtins;
mod escape;
mod expr;
mod parse;
mod render;
mod time;
mod value;

use std::collections::HashMap;
use std::fmt;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use serde_json::{Map, Value as Json};

pub use value::{Loop, Value};

/// Finds the templates that others name: the layouts of `@extends`, the views of `@include`,
/// and `components.name` for `<x-name>`. It should return templates parsed by the environment
/// that renders, and may cache them.
pub trait Loader {
    /// The template named `name`.
    ///
    /// # Errors
    ///
    /// Fails when there's no such template, or it can't be read or parsed.
    fn load(&self, name: &str) -> Result<Arc<Template>, Error>;
}

/// How [`Environment::render_with`] renders.
#[derive(Clone, Copy)]
pub struct Options<'r> {
    /// Loads the other templates a template names. Without one, they fail to render.
    pub loader: Option<&'r dyn Loader>,
    /// Renders only this block, from the most derived template that defines it.
    pub block: Option<&'r str>,
    /// Escapes values as HTML, which is the default. Plain text, such as an email's text body,
    /// turns it off.
    pub escape: bool,
    /// Values that win over the data's, such as markup to print unescaped.
    pub values: &'r [(&'r str, Value<'r>)],
    /// The most bytes a render may write before it fails, which stops a runaway loop from
    /// exhausting memory. Unlimited by default.
    pub max_output: usize,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Self {
            loader: None,
            block: None,
            escape: true,
            values: &[],
            max_output: usize::MAX,
        }
    }
}

/// A function or pipe. Pipes get their input as the first argument. A function may return a
/// value that borrows from its arguments, such as one of them, without copying it.
pub type Function = dyn for<'a> Fn(&[Value<'a>]) -> Result<Value<'a>, String> + Send + Sync;

/// Function names to their indexes. Names are short and looked up for every call while
/// parsing, where FNV beats the default `SipHash`, and nothing about them is attacker-chosen.
pub(crate) type Names = HashMap<Box<str>, usize, BuildHasherDefault<Fnv>>;

#[derive(Default)]
pub(crate) struct Fnv(u64);

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut hash = if self.0 == 0 { 0xcbf2_9ce4_8422_2325 } else { self.0 };
        for byte in bytes {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = hash;
    }
}

static ENVIRONMENTS: AtomicU64 = AtomicU64::new(0);

/// The functions and pipes templates can call. Templates are parsed against one environment
/// and render with it.
pub struct Environment {
    id: u64,
    names: crate::Names,
    functions: Vec<Box<Function>>,
}

impl Default for Environment {
    fn default() -> Self {
        Self::new()
    }
}

impl Environment {
    /// An environment with the built-in pipes and functions: `raw`, `json`, `upper`, `lower`,
    /// `trim`, `length`, `first`, `last`, `join`, `round`, `where`, `truncate`, `number`,
    /// `filesize`, `date`, `ago`, `range(..)`, `attrs(..)`, `classes(..)`, and `styles(..)`.
    #[must_use]
    pub fn new() -> Self {
        let mut environment = Self {
            id: ENVIRONMENTS.fetch_add(1, Ordering::Relaxed),
            names: Names::default(),
            functions: Vec::new(),
        };
        builtins::register(&mut environment);
        environment
    }

    /// Adds a function that templates call as `name(..)` or as a pipe, `value | name:arg`.
    /// Adding a name again replaces it, even for templates already parsed.
    pub fn add_function<F>(&mut self, name: &str, function: F) -> &mut Self
    where
        F: for<'a> Fn(&[Value<'a>]) -> Result<Value<'a>, String> + Send + Sync + 'static,
    {
        if let Some(&index) = self.names.get(name) {
            self.functions[index] = Box::new(function);
        } else {
            self.names.insert(name.into(), self.functions.len());
            self.functions.push(Box::new(function));
        }
        self
    }

    /// Parses a template. Unknown functions, pipes, and methods fail here rather than when
    /// rendering.
    ///
    /// # Errors
    ///
    /// Fails when the template's syntax is invalid, with the line.
    pub fn parse(&self, name: &str, source: &str) -> Result<Template, Error> {
        let source: Box<str> = source.into();
        let parsed = parse::parse(&source, &self.names).map_err(|(message, at)| Error {
            message,
            template: name.into(),
            line: Some(parse::line_at(&source, at)),
            column: Some(parse::column_at(&source, at)),
        })?;
        Ok(Template {
            name: name.into(),
            size_hint: AtomicUsize::new(source.len()),
            source,
            parsed,
            environment: self.id,
        })
    }

    /// Renders HTML, escaping values. `data` is searched from the last map to the first.
    ///
    /// # Errors
    ///
    /// Fails when an expression can't be evaluated, such as comparing a list with a number.
    ///
    /// # Panics
    ///
    /// Panics when the template was parsed by another environment.
    pub fn render(&self, template: &Template, data: &[&Map<String, Json>]) -> Result<String, Error> {
        self.render_with(template, data, Options::default())
    }

    /// Renders plain text, such as an email's text body, without escaping values.
    ///
    /// # Errors
    ///
    /// Fails when an expression can't be evaluated.
    ///
    /// # Panics
    ///
    /// Panics when the template was parsed by another environment.
    pub fn render_text(&self, template: &Template, data: &[&Map<String, Json>]) -> Result<String, Error> {
        self.render_with(
            template,
            data,
            Options {
                escape: false,
                ..Options::default()
            },
        )
    }

    /// Renders with a loader for the templates this one names, or only one of its blocks.
    ///
    /// # Errors
    ///
    /// Fails when an expression can't be evaluated, or a template it names can't be loaded,
    /// with the template and line where it failed.
    ///
    /// # Panics
    ///
    /// Panics when the template was parsed by another environment.
    pub fn render_with(
        &self,
        template: &Template,
        data: &[&Map<String, Json>],
        options: Options<'_>,
    ) -> Result<String, Error> {
        assert_eq!(
            template.environment, self.id,
            "the template `{}` was parsed by another environment",
            template.name
        );

        let run = render::Run {
            environment: self,
            loader: options.loader,
            escape: options.escape,
            max_output: options.max_output,
            stacks: std::cell::RefCell::new(Vec::new()),
            has_stacks: std::cell::Cell::new(false),
            once: std::cell::RefCell::new(Vec::new()),
        };
        let data = render::Data {
            maps: data.to_vec(),
            values: options.values.to_vec(),
            parent: None,
        };
        let mut out = String::with_capacity(template.size_hint.load(Ordering::Relaxed));
        render::render(&run, template, &data, options.block, 0, &mut out)
            .map_err(|failure| failure.locate(template))?;
        if run.has_stacks.get() {
            render::fill_stacks(&run, &mut out);
        }
        template.size_hint.store(out.len(), Ordering::Relaxed);
        Ok(out)
    }
}

/// A parsed template.
#[derive(Debug)]
pub struct Template {
    name: Box<str>,
    /// Text nodes and names point into the source instead of holding copies.
    source: Box<str>,
    parsed: parse::Parsed,
    environment: u64,
    size_hint: AtomicUsize,
}

impl Template {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The template's source, as it was parsed.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    fn error(&self, message: String, at: u32) -> Error {
        Error {
            message,
            template: self.name.clone(),
            line: Some(parse::line_at(&self.source, at)),
            column: Some(parse::column_at(&self.source, at)),
        }
    }
}

/// A template that couldn't be parsed or rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
    template: Box<str>,
    line: Option<u32>,
    column: Option<u32>,
}

impl Error {
    /// An error in `template` without a line, such as a [`Loader`]'s.
    #[must_use]
    pub fn new(message: impl Into<String>, template: &str) -> Self {
        Self {
            message: message.into(),
            template: template.into(),
            line: None,
            column: None,
        }
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    #[must_use]
    pub fn template(&self) -> &str {
        &self.template
    }

    /// The 1-based line the error is on, when it's in the template's source.
    #[must_use]
    pub const fn line(&self) -> Option<u32> {
        self.line
    }

    /// The 1-based column, in characters, where the directive or expression that failed starts.
    #[must_use]
    pub const fn column(&self) -> Option<u32> {
        self.column
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.line, self.column) {
            (Some(line), Some(column)) => {
                write!(f, "{} ({}, line {line}, column {column})", self.message, self.template)
            }
            (Some(line), None) => write!(f, "{} ({}, line {line})", self.message, self.template),
            _ => write!(f, "{} ({})", self.message, self.template),
        }
    }
}

impl std::error::Error for Error {}
