//! The `logo` template function, which renders an AI provider's logo from
//! [LobeHub's icons](https://lobehub.com/icons) as an inline `<svg>`:
//!
//! ```html
//! {{ logo('claude-color') }}
//! {{ logo('openai', { class: 'size-5' }) }}
//! ```
//!
//! The default `class` is `size-4`. Logos without `-color` are drawn in `currentColor`, so they
//! follow the text color. They're decorative, since a provider's name always appears beside its
//! logo.

use laravel::embed::Embedded;
use serde_json::Value as Json;
use stencil::Value;

/// The icons from the `@lobehub/icons-static-svg` npm package, embedded so a deployed binary has
/// them.
static LOBEHUB: Embedded = laravel::embed!("node_modules/@lobehub/icons-static-svg/icons");

pub fn logo<'a>(args: &[Value<'a>]) -> Result<Value<'a>, String> {
    let name = args
        .first()
        .and_then(Value::as_str)
        .ok_or("`logo` needs a logo's name")?;
    let mut class = None;
    for (key, value) in crate::icons::options(args.get(1), "logo")? {
        match (key.as_str(), value) {
            ("class", Json::String(value)) => class = Some(value.clone()),
            _ => return Err(format!("`logo` has no option `{key}`, only `class`")),
        }
    }

    let unknown = || format!("there's no logo called `{name}`");

    if !name
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(unknown());
    }

    let file = LOBEHUB.get(&format!("{name}.svg")).ok_or_else(unknown)?;
    let file = std::str::from_utf8(file).map_err(|_| unknown())?;
    let open = file.find("<svg").ok_or_else(unknown)?;
    let open_end = open + file[open..].find('>').ok_or_else(unknown)?;
    let close = file.rfind("</svg>").ok_or_else(unknown)?;

    // The file's own `<svg>` sizes the logo to the text with inline styles, so only the attributes
    // that draw it are kept.
    let tag = &file[open..open_end];
    let kept: String = ["viewBox", "fill", "fill-rule", "xmlns"]
        .iter()
        .filter_map(|name| attribute(tag, name).map(|value| format!(r#" {name}="{value}""#)))
        .collect();
    let children = without_title(&file[open_end + 1..close]);
    let class = escape(class.as_deref().unwrap_or("size-4"));

    Ok(Value::safe(format!(
        r#"<svg class="{class}"{kept} aria-hidden="true">{children}</svg>"#
    )))
}

/// The value of attribute `name` in an opening tag, such as `viewBox` in `<svg viewBox="..">`.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.find(&format!(r#" {name}=""#))? + name.len() + 3;
    let end = start + tag[start..].find('"')?;

    Some(&tag[start..end])
}

/// The logo's shapes without its `<title>`, which would show as a tooltip and repeat the name.
fn without_title(children: &str) -> String {
    match (children.find("<title>"), children.find("</title>")) {
        (Some(start), Some(end)) => format!("{}{}", &children[..start], &children[end + "</title>".len()..]),
        _ => children.to_owned(),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
