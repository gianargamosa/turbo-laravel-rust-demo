//! Renders the app's `.html` views with [nang](https://github.com/gianargamosa/nang). A package's views, named
//! `package::view`, are written in Jinja's syntax, so the app overrides each one it renders with
//! a nang view at `resources/views/vendor/<package>/`, as the framework's two auth emails are.
//!
//! Views get the framework's helpers in nang's syntax, where options are an object after the
//! other arguments: `route('posts::show', post)`, `csrf_field()`, `method_field('DELETE')`,
//! `old('email', '')`, `error('email', { form: 'login' })`, `session('notice')`,
//! `vite(['resources/js/app.js'])`, `url('/about')`, `dom_id('post', post)`, and the app's `t`,
//! `icon`, `logo`, and `markdown`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock, Weak};

use laravel::session::Session;
use laravel::view::{Engine, Html, TemplateError, ViewFinder};
use nang::{Environment, Loader, Options, Value};
use serde_json::{Map, Value as Json};

use crate::routes::names;
use crate::{i18n, icons, logos, markdown};

type Templates = HashMap<String, Arc<nang::Template>>;

/// The most a view may render, so a loop over runaway data fails instead of exhausting memory.
const MAX_OUTPUT: usize = 16 * 1024 * 1024;

pub struct Nang {
    environment: Environment,
    /// Parsed templates for each application, which tests may run several of at once.
    cache: RwLock<Vec<(Weak<ViewFinder>, Templates)>>,
}

impl Nang {
    #[must_use]
    pub fn new() -> Self {
        let mut environment = Environment::new();
        register(&mut environment);
        Self {
            environment,
            cache: RwLock::default(),
        }
    }

    fn cached(&self, finder: &Arc<ViewFinder>, name: &str) -> Option<Arc<nang::Template>> {
        let cache = self.cache.read().unwrap_or_else(PoisonError::into_inner);
        cache
            .iter()
            .find(|(app, _)| std::ptr::eq(app.as_ptr(), Arc::as_ptr(finder)))
            .and_then(|(_, templates)| templates.get(name).cloned())
    }

    fn remember(&self, finder: &Arc<ViewFinder>, name: &str, template: &Arc<nang::Template>) {
        let mut cache = self.cache.write().unwrap_or_else(PoisonError::into_inner);
        cache.retain(|(app, _)| app.strong_count() > 0);
        let index = match cache
            .iter()
            .position(|(app, _)| std::ptr::eq(app.as_ptr(), Arc::as_ptr(finder)))
        {
            Some(index) => index,
            None => {
                cache.push((Arc::downgrade(finder), HashMap::new()));
                cache.len() - 1
            }
        };
        cache[index].1.insert(name.to_owned(), Arc::clone(template));
    }
}

impl Nang {
    /// Parses a view without rendering it, which reports syntax errors and unknown helpers.
    ///
    /// # Errors
    ///
    /// Fails with the line of the first error.
    pub fn check(&self, name: &str, source: &str) -> Result<(), nang::Error> {
        self.environment.parse(name, source).map(drop)
    }
}

impl Default for Nang {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine for Nang {
    fn render(&self, view: &laravel::view::Template<'_>) -> laravel::Result<Html> {
        let views = Views { engine: self, view };
        let template = views.load(view.name()).map_err(|error| views.error(&error))?;

        let layers = view.data_layers();
        let globals = globals(view);
        let markup: Vec<(&str, Value<'_>)> = layers
            .markup
            .iter()
            .map(|(name, html)| (name.as_str(), Value::safe(html.as_str())))
            .collect();
        let options = Options {
            loader: Some(&views),
            block: view.block(),
            escape: !view.is_plain_text(),
            values: &markup,
            max_output: MAX_OUTPUT,
        };

        let _current = Current::enter(view);
        let html = self
            .environment
            .render_with(
                &template,
                &[&globals, layers.shared, layers.request, layers.view],
                options,
            )
            .map_err(|error| views.error(&error))?;
        Ok(Html::raw(html))
    }
}

/// Finds and parses the views a render names, reading them again on every render in debug mode.
struct Views<'v, 't> {
    engine: &'v Nang,
    view: &'v laravel::view::Template<'t>,
}

impl Loader for Views<'_, '_> {
    fn load(&self, name: &str) -> Result<Arc<nang::Template>, nang::Error> {
        let finder = self.view.finder();
        if !self.view.debug()
            && let Some(template) = self.engine.cached(finder, name)
        {
            return Ok(template);
        }

        let missing = |error: &dyn std::fmt::Display| nang::Error::new(error.to_string(), name);
        let file = finder.find_with(name, &["html"]).map_err(|error| missing(&error))?;
        let source = file.contents().map_err(|error| missing(&error))?;
        let template = self
            .engine
            .environment
            .parse(name, &source)
            .map_err(|error| match name.split_once("::") {
                Some((package, view)) => nang::Error::new(
                    format!(
                        "`{name}` is the {package} package's Jinja view, which this app doesn't render: \
                         override it with a nang view at resources/views/vendor/{package}/{}.html ({error})",
                        view.replace('.', "/")
                    ),
                    name,
                ),
                None => error,
            })?;
        let template = Arc::new(template);
        if !self.view.debug() {
            self.engine.remember(finder, name, &template);
        }
        Ok(template)
    }
}

impl Views<'_, '_> {
    /// The error at its view's file and line, for the debug page.
    fn error(&self, error: &nang::Error) -> laravel::Error {
        let file = self.view.finder().find_with(error.template(), &["html"]).ok();
        let path = file
            .as_ref()
            .map_or_else(|| self.view.path().to_owned(), |file| file.path.clone());
        let mut located = TemplateError::new(error.message(), path);
        if let Some(line) = error.line() {
            located = located.line(line as usize);
        }
        if let Some(contents) = file.and_then(|file| file.contents().ok()) {
            located = located.contents(contents);
        }
        located.into()
    }
}

/// The values every view sees, under the view's own data.
fn globals(view: &laravel::view::Template<'_>) -> Map<String, Json> {
    let config = view.config();
    let mut globals = Map::new();
    globals.insert("app_name".into(), Json::from(config.app.name.clone()));
    globals.insert("app_url".into(), Json::from(config.app.url.clone()));
    globals.insert("year".into(), Json::from(laravel::now().year()));
    globals.insert(
        "mail_logo".into(),
        serde_json::to_value(&config.mail.logo).unwrap_or_default(),
    );
    globals
}

/// What the helpers of the render on this thread read: its session, old input, and errors.
struct Current {
    session: Option<Session>,
    old_input: Option<Map<String, Json>>,
    errors: Json,
    form_errors: Json,
}

thread_local! {
    static CURRENT: RefCell<Vec<Current>> = const { RefCell::new(Vec::new()) };
}

/// Ends a render's [`Current`] when dropped, so a failed render leaves nothing behind.
struct Entered;

impl Current {
    fn enter(view: &laravel::view::Template<'_>) -> Entered {
        let layers = view.data_layers();
        let find = |name: &str| {
            [layers.view, layers.request, layers.shared]
                .into_iter()
                .find_map(|layer| layer.get(name))
                .cloned()
                .unwrap_or(Json::Null)
        };
        let current = Self {
            session: view.session().cloned(),
            old_input: view.old_input().cloned(),
            errors: find("errors"),
            form_errors: find("form_errors"),
        };
        CURRENT.with(|stack| stack.borrow_mut().push(current));
        Entered
    }

    fn with<R>(read: impl FnOnce(&Self) -> R) -> Result<R, String> {
        CURRENT.with(|stack| {
            stack
                .borrow()
                .last()
                .map(read)
                .ok_or_else(|| "view helpers only work while a view renders".to_owned())
        })
    }
}

impl Drop for Entered {
    fn drop(&mut self) {
        CURRENT.with(|stack| stack.borrow_mut().pop());
    }
}

fn register(environment: &mut Environment) {
    environment
        .add_function("t", i18n::template_function)
        .add_function("icon", icons::icon)
        .add_function("logo", logos::logo)
        .add_function("markdown", markdown::filter)
        .add_function("route", route)
        .add_function("url", |args| Ok(Value::from(laravel::url::to(&text(args, 0, "url")?))))
        .add_function("vite", vite)
        .add_function("csrf_field", |_| {
            let field = laravel::session::csrf_field().map_err(|error| error.to_string())?;
            Ok(Value::safe(field.into_string()))
        })
        .add_function("csrf_token", |_| {
            laravel::session::csrf_token()
                .map(Value::from)
                .map_err(|error| error.to_string())
        })
        .add_function("method_field", method_field)
        .add_function("session", session)
        .add_function("old", old)
        .add_function("error", error)
        .add_function("dom_id", dom_id);
}

fn text(args: &[Value<'_>], index: usize, helper: &str) -> Result<String, String> {
    args.get(index)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("`{helper}` needs a string"))
}

/// `route('posts::show', post)`: the URL of a route, named by the end of its handler's path.
fn route<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let name = text(args, 0, "route")?;
    let params = args[1..]
        .iter()
        .map(|param| names::Param(param.clone().into_json()))
        .collect();
    match names::url(&name, params) {
        Some(url) => url.map(Value::from).map_err(|error| error.to_string()),
        None => Err(format!(
            "there's no route named `{name}` for views: add its handler in `src/routes/names.rs`"
        )),
    }
}

/// `vite(['resources/css/app.css', 'resources/js/app.js'])`, or the entries as arguments.
fn vite<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let mut entries = Vec::new();
    for arg in args {
        match arg.as_json() {
            Some(Json::Array(items)) => entries.extend(items.iter().filter_map(Json::as_str).map(str::to_owned)),
            _ => entries.push(arg.as_str().ok_or("`vite` takes paths")?.to_owned()),
        }
    }
    Ok(Value::safe(laravel::view::vite(entries).into_string()))
}

/// `method_field('DELETE')`: the hidden `_method` input that lets an HTML form send `PUT`,
/// `PATCH`, or `DELETE`.
fn method_field<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let method = text(args, 0, "method_field")?.to_ascii_uppercase();
    if !matches!(method.as_str(), "PUT" | "PATCH" | "DELETE") {
        return Err(format!(
            "`method_field` takes `PUT`, `PATCH`, or `DELETE`, not `{method}`"
        ));
    }
    Ok(Value::safe(format!(
        r#"<input type="hidden" name="_method" value="{method}">"#
    )))
}

/// `session('notice')`: a value from the session the view renders with.
fn session<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let key = text(args, 0, "session")?;
    let value = Current::with(|current| {
        current
            .session
            .as_ref()
            .map(|session| session.get::<Json>(&key))
            .ok_or("`session()` needs a session: use it in routes of the `web` group, which start one")
    })??;
    Ok(value.map_or(Value::Null, Value::owned))
}

/// `old('email', default)`: the input a failed form sent, by its dotted name, or `default`
/// when it sent none or an empty field, which input arrives as null.
fn old<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let name = text(args, 0, "old")?;
    let value = Current::with(|current| {
        current
            .old_input
            .as_ref()
            .and_then(|input| dotted(input, &name).cloned())
            .or_else(|| current.session.as_ref().and_then(|session| session.old::<Json>(&name)))
            .filter(|value| !value.is_null())
    })?;
    Ok(match value {
        Some(value) => Value::owned(value),
        None => args.get(1).cloned().unwrap_or(Value::Null),
    })
}

/// `error('email')` or `error('email', { form: 'login' })`: the field's first message.
fn error<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let field = text(args, 0, "error")?;
    let form = icons::options(args.get(1), "error")?
        .find(|(key, _)| *key == "form")
        .and_then(|(_, form)| form.as_str().map(str::to_owned));

    let message = Current::with(|current| {
        let errors = match &form {
            Some(form) => current.form_errors.get(form),
            None => Some(&current.errors),
        };
        errors
            .and_then(|errors| errors.get(&field))
            .and_then(|messages| messages.get(0))
            .cloned()
    })?;
    Ok(message.map_or(Value::Null, Value::owned))
}

/// `dom_id('post', post)` is `post_7`, `dom_id('post')` is `new_post`, and
/// `dom_id('post', post, 'edit')` is `edit_post_7`.
fn dom_id<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let name = text(args, 0, "dom_id")?;
    let id = args.get(1).filter(|record| !record.is_null()).map(|record| {
        let id = match record.as_json() {
            Some(Json::Object(fields)) => fields.get("id").cloned().unwrap_or(Json::Null),
            _ => record.clone().into_json(),
        };
        match id {
            Json::String(id) => id,
            id => id.to_string(),
        }
    });
    let prefix = args.get(2).and_then(Value::as_str);

    Ok(Value::from(match (id, prefix) {
        (Some(id), Some(prefix)) => format!("{prefix}_{}", turbo::dom_id(&name, id)),
        (Some(id), None) => turbo::dom_id(&name, id),
        (None, prefix) => format!("{}_{name}", prefix.unwrap_or("new")),
    }))
}

/// The value at a dotted path such as `address.city` or `items.0`.
fn dotted<'j>(input: &'j Map<String, Json>, name: &str) -> Option<&'j Json> {
    let mut parts = name.split('.');
    let mut value = input.get(parts.next()?)?;
    for part in parts {
        value = match value {
            Json::Object(fields) => fields.get(part)?,
            Json::Array(items) => items.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(value)
}
