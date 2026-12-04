//! The app's text in each language, from the YAML files in `locales/`, named `<group>.<locale>.yml`.
//!
//! Translate in Rust with [`t!`], and in templates with `t("key", name=value)`. Both read the
//! locale [`set_locale`] chose for the request.

use laravel::context::{self, Context};
use laravel::http::{Next, middleware};
use laravel::prelude::*;
use laravel::view::minijinja::value::{Kwargs, Value};

/// The locale used when the browser asks for none the app has, and for a missing translation.
pub const FALLBACK: &str = "en";

const LOCALE: &str = "locale";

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

/// Pick the request's locale from its `Accept-Language` header, and share it with the views for
/// `<html lang>`.
#[middleware]
pub async fn set_locale(request: Request, next: Next) -> Response {
    let locale = negotiate(request.header("accept-language").unwrap_or_default());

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

/// The `t` template function: `{{ t("chats.title") }}` or `{{ t("chats.count", count=3) }}`.
pub fn template_function(key: &str, kwargs: Kwargs) -> Result<String, laravel::view::minijinja::Error> {
    let args = kwargs
        .args()
        .map(|name| Ok((name, kwargs.get::<Value>(name)?.to_string())))
        .collect::<Result<Vec<_>, laravel::view::minijinja::Error>>()?;

    Ok(translate(key, &args))
}

/// The `t` template filter, for a message that may be a key: `{{ error("content")|t }}`. A key,
/// such as one a validation rule's `.message(..)` gives, is translated, and any other message,
/// such as the framework's own, is shown as it is.
pub fn template_filter(message: String) -> String {
    crate::_rust_i18n_try_translate(&locale(), &message)
        .map(|text| text.into_owned())
        .unwrap_or(message)
}
