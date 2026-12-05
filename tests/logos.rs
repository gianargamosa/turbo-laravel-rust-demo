use app::logos::logo;
use serde_json::{Value as Json, json};
use stencil::Value;

fn render(name: &str, options: Json) -> String {
    logo(&[Value::from(name), Value::owned(options)]).unwrap().to_text()
}

#[test]
fn renders_a_provider_logo_as_inline_svg() {
    let svg = render("openai", json!(null));

    assert!(
        svg.starts_with(r#"<svg class="size-4" viewBox="0 0 24 24" fill="currentColor""#),
        "{svg}"
    );
    assert!(svg.ends_with("</svg>"));
    assert!(svg.contains("<path"));
}

#[test]
fn drops_the_files_own_sizing_and_title() {
    let svg = render("claude-color", json!({ "class": "size-5 shrink-0" }));

    assert!(svg.starts_with(r#"<svg class="size-5 shrink-0""#), "{svg}");
    assert!(svg.contains(r#"aria-hidden="true""#));
    assert!(!svg.contains("1em"));
    assert!(!svg.contains("style="));
    assert!(!svg.contains("<title>"));
}

#[test]
fn every_provider_has_its_logo() {
    for name in [
        "claude-color",
        "openai",
        "gemini-color",
        "deepseek-color",
        "azure-color",
        "groq",
        "mistral-color",
        "openrouter-color",
        "xai",
    ] {
        render(name, json!(null));
    }
}

#[test]
fn an_unknown_logo_is_an_error() {
    assert!(logo(&[Value::from("skynet")]).is_err());
    assert!(logo(&[Value::from("../secrets")]).is_err());
    assert!(logo(&[Value::from("openai"), Value::owned(json!({ "size": 4 }))]).is_err());
}
