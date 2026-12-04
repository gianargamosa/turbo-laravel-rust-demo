//! The `markdown` template filter, for the assistant's replies: `{{ message.content | markdown }}`.

use laravel::view::minijinja::Value;
use markdown::Options;

/// Render GitHub-flavored Markdown. Raw HTML in the text is escaped and links with protocols such
/// as `javascript:` are dropped, so a reply can't put markup or scripts on the page.
pub fn to_html(text: &str) -> String {
    // Only MDX, which isn't turned on, makes rendering fail.
    markdown::to_html_with_options(text, &Options::gfm()).unwrap_or_else(|_| markdown::to_html(text))
}

pub fn filter(text: &str) -> Value {
    Value::from_safe_string(to_html(text))
}
