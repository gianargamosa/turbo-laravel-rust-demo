//! The `icon` template function, which renders a [Lucide](https://lucide.dev/icons) icon as an
//! inline `<svg>`:
//!
//! ```html
//! {{ icon('house') }}
//! {{ icon('loader', { class: 'size-4 animate-spin', stroke_width: 2 }) }}
//! {{ icon('trash', { size: 16, stroke: 'red', aria_label: 'Delete', aria_hidden: false }) }}
//! ```
//!
//! Every option is an SVG attribute, with underscores as dashes, and replaces the default of
//! the same name. `false` or `null` leaves an attribute out, and `true` writes it bare.
//! `size` sets both `width` and `height`. The default `class` is `size-4`, after which the icon
//! keeps Lucide's own `lucide lucide-{name}` classes.

use std::fmt::Write;

use laravel::embed::Embedded;
use serde_json::Value as Json;
use stencil::Value;

/// The icons from the `lucide-static` npm package, embedded so a deployed binary has them.
static LUCIDE: Embedded = laravel::embed!("node_modules/lucide-static/icons");

/// Lucide's own attributes, except a lighter stroke to match the app's design.
const DEFAULTS: [(&str, &str); 10] = [
    ("xmlns", "http://www.w3.org/2000/svg"),
    ("width", "24"),
    ("height", "24"),
    ("viewBox", "0 0 24 24"),
    ("fill", "none"),
    ("stroke", "currentColor"),
    ("stroke-width", "1.5"),
    ("stroke-linecap", "round"),
    ("stroke-linejoin", "round"),
    ("aria-hidden", "true"),
];

pub fn icon<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let name = args
        .first()
        .and_then(Value::as_str)
        .ok_or("`icon` needs an icon's name")?;
    let children = children(name)?;
    let mut svg: Vec<(String, Option<String>)> = DEFAULTS
        .iter()
        .map(|(key, value)| (key.to_string(), Some(value.to_string())))
        .collect();
    let mut class = "size-4".to_owned();

    for (key, value) in options(args.get(1), "icon")? {
        match key.as_str() {
            "class" => class = attribute(value).unwrap_or_default(),
            "size" => {
                set(&mut svg, "width", attribute(value));
                set(&mut svg, "height", attribute(value));
            }
            _ => set(&mut svg, &key.replace('_', "-"), attribute(value)),
        }
    }

    let mut html = format!(r#"<svg class="{} lucide lucide-{}""#, escape(&class), escape(name));
    for (key, value) in &svg {
        match value {
            Some(value) if value.is_empty() => write!(html, " {}", escape(key)),
            Some(value) => write!(html, r#" {}="{}""#, escape(key), escape(value)),
            None => continue,
        }
        .expect("writing to a String can't fail");
    }
    write!(html, ">{children}</svg>").expect("writing to a String can't fail");

    Ok(Value::safe(html))
}

/// A helper's options, the object after its other arguments.
pub(crate) fn options<'v>(
    value: Option<&'v Value<'_>>,
    helper: &str,
) -> Result<impl Iterator<Item = (&'v String, &'v Json)>, String> {
    let entries = match value.map(|value| (value, value.as_json())) {
        None => None,
        Some((_, Some(Json::Object(entries)))) => Some(entries),
        Some((value, _)) if value.is_null() => None,
        Some(_) => {
            return Err(format!(
                "`{helper}` takes its options as an object, as in `{{ class: 'size-4' }}`"
            ));
        }
    };
    Ok(entries.into_iter().flatten())
}

/// The shapes inside the icon's `<svg>`, without the file's whitespace.
fn children(name: &str) -> Result<String, String> {
    let unknown = || format!("there's no Lucide icon called `{name}`");

    if !name
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(unknown());
    }

    let file = LUCIDE.get(&format!("{name}.svg")).ok_or_else(unknown)?;
    let file = std::str::from_utf8(file).map_err(|_| unknown())?;
    let start = file
        .find("<svg")
        .and_then(|svg| file[svg..].find('>').map(|end| svg + end + 1));
    let end = file.rfind("</svg>");

    match (start, end) {
        (Some(start), Some(end)) => Ok(file[start..end].lines().map(str::trim).collect()),
        _ => Err(unknown()),
    }
}

/// An attribute's value: `None` leaves it out, and an empty value writes it bare.
fn attribute(value: &Json) -> Option<String> {
    match value {
        Json::Null | Json::Bool(false) => None,
        Json::Bool(true) => Some(String::new()),
        Json::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

fn set(attributes: &mut Vec<(String, Option<String>)>, key: &str, value: Option<String>) {
    match attributes.iter_mut().find(|(existing, _)| existing == key) {
        Some((_, existing)) => *existing = value,
        None => attributes.push((key.to_owned(), value)),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
