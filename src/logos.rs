//! The `logo` template function, which renders an AI provider's logo from
//! [LobeHub's icons](https://lobehub.com/icons) as an inline `<svg>`:
//!
//! ```html
//! {{ logo("claude-color") }}
//! {{ logo("openai", class="size-5") }}
//! ```
//!
//! The default `class` is `size-4`. Logos without `-color` are drawn in `currentColor`, so they
//! follow the text color. They're decorative, since a provider's name always appears beside its
//! logo.

use laravel::embed::Embedded;
use laravel::view::minijinja::value::Kwargs;
use laravel::view::minijinja::{Error, ErrorKind, Value};

/// The icons from the `@lobehub/icons-static-svg` npm package, embedded so a deployed binary has
/// them.
static LOBEHUB: Embedded = laravel::embed!("node_modules/@lobehub/icons-static-svg/icons");

pub fn logo(name: &str, attributes: Kwargs) -> Result<Value, Error> {
    let class: Option<String> = attributes.get("class")?;
    attributes.assert_all_used()?;

    let unknown = || Error::new(ErrorKind::InvalidOperation, format!("there's no logo called `{name}`"));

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

    Ok(Value::from_safe_string(format!(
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
