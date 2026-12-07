//! The app's text in each language, from the YAML files in `locales/`, named `<group>.<locale>.yml`.
//!
//! Translate in Rust with [`t!`], and in templates with `t('key', { name: value })`. Both read
//! the locale [`set_locale`] chose for the request.

use laravel::context::{self, Context};
use laravel::http::{Next, middleware};
use laravel::prelude::*;
use nang::Value;
use serde_json::Value as Json;

/// The locale used when the browser asks for none the app has, and for a missing translation.
pub const FALLBACK: &str = "en";

const LOCALE: &str = "locale";

/// The cookie that keeps the language a visitor picked in the switcher.
pub const COOKIE: &str = "locale";

/// Translate `key` into the request's locale, filling `%{name}` placeholders from `name = value`.
macro_rules! t {
    ($key:expr $(,)?) => {
        $crate::i18n::translate($key, &[])
    };
    ($key:expr, $($name:ident = $value:expr),+ $(,)?) => {
        $crate::i18n::translate($key, &[$((stringify!($name), $value.to_string())),+])
    };
}

pub(crate) use t;

/// Pick the request's locale from the language the visitor picked, or else their
/// `Accept-Language` header, and share it with the views for `<html lang>` and the switcher.
#[middleware]
pub async fn set_locale(request: Request, next: Next) -> Response {
    let locale = request
        .cookie(COOKIE)
        .filter(|picked| is_available(picked))
        .unwrap_or_else(|| negotiate(request.header("accept-language").unwrap_or_default()));

    context::add_hidden(LOCALE, &locale);
    laravel::view::share(LOCALE, locale);

    next.run(request).await
}

/// The first locale in an `Accept-Language` header the app has, matching `en-US` to `en`.
pub fn negotiate(accept_language: &str) -> String {
    let available = rust_i18n::available_locales!();

    accept_language
        .split(',')
        .filter_map(|range| range.split(';').next())
        .map(str::trim)
        .find_map(|tag| {
            let language = tag.split('-').next().unwrap_or(tag);

            [tag, language]
                .into_iter()
                .find_map(|candidate| available.iter().find(|locale| locale.eq_ignore_ascii_case(candidate)))
        })
        .map(|locale| locale.to_string())
        .unwrap_or_else(|| FALLBACK.to_owned())
}

pub fn is_available(locale: &str) -> bool {
    rust_i18n::available_locales!()
        .iter()
        .any(|available| *available == locale)
}

/// The locale of the current request, or the fallback outside of one.
pub fn locale() -> String {
    Context::current()
        .and_then(|_| context::get_hidden(LOCALE))
        .unwrap_or_else(|| FALLBACK.to_owned())
}

pub fn translate(key: &str, args: &[(&str, String)]) -> String {
    let text = crate::_rust_i18n_translate(&locale(), key);

    if args.is_empty() {
        return text.into_owned();
    }

    let (names, values): (Vec<&str>, Vec<String>) = args.iter().cloned().unzip();

    rust_i18n::replace_patterns(&text, &names, &values)
}

/// The `t` template function: `{{ t('chats.title') }}` or `{{ t('chats.count', { count: 3 }) }}`.
///
/// As a pipe, it translates a message that may be a key: `{{ error('content') | t }}`. A key,
/// such as one a validation rule's `.message(..)` gives, is translated, and any other message,
/// such as the framework's own, is shown as it is.
pub fn template_function<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let Some(key) = args.first() else {
        return Err("`t` needs a key".into());
    };
    if key.is_null() {
        return Ok(Value::Null);
    }
    let key = key.to_text();
    let replacements = crate::icons::options(args.get(1), "t")?
        .map(|(name, value)| {
            let value = match value {
                Json::String(text) => text.clone(),
                other => other.to_string(),
            };
            (name.as_str(), value)
        })
        .collect::<Vec<_>>();

    let Some(text) = crate::_rust_i18n_try_translate(&locale(), &key) else {
        return Ok(Value::from(key));
    };
    if replacements.is_empty() {
        return Ok(Value::from(text.into_owned()));
    }
    let (names, values): (Vec<&str>, Vec<String>) = replacements.into_iter().unzip();
    Ok(Value::from(rust_i18n::replace_patterns(&text, &names, &values)))
}
