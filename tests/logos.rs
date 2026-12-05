use app::logos::logo;
use laravel::view::minijinja::Value;
use laravel::view::minijinja::value::Kwargs;

fn render(name: &str, attributes: &[(&str, Value)]) -> String {
    let attributes = Kwargs::from_iter(attributes.iter().map(|(key, value)| (*key, value.clone())));

    logo(name, attributes).unwrap().to_string()
}

#[test]
fn renders_a_provider_logo_as_inline_svg() {
    let svg = render("openai", &[]);

    assert!(
        svg.starts_with(r#"<svg class="size-4" viewBox="0 0 24 24" fill="currentColor""#),
        "{svg}"
    );
    assert!(svg.ends_with("</svg>"));
    assert!(svg.contains("<path"));
}

#[test]
fn drops_the_files_own_sizing_and_title() {
    let svg = render("claude-color", &[("class", Value::from("size-5 shrink-0"))]);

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
        render(name, &[]);
    }
}

#[test]
fn an_unknown_logo_is_an_error() {
    assert!(logo("skynet", Kwargs::from_iter(std::iter::empty::<(&str, Value)>())).is_err());
    assert!(logo("../secrets", Kwargs::from_iter(std::iter::empty::<(&str, Value)>())).is_err());
}
