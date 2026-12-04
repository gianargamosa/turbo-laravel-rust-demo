use app::icons::icon;
use app::models::User;
use laravel::testing::prelude::*;
use laravel::view::minijinja::Value;
use laravel::view::minijinja::value::Kwargs;

fn render(name: &str, attributes: &[(&str, Value)]) -> String {
    let attributes = Kwargs::from_iter(attributes.iter().map(|(key, value)| (*key, value.clone())));

    icon(name, attributes).unwrap().to_string()
}

#[test]
fn renders_a_lucide_icon_as_inline_svg() {
    assert_eq!(
        render("house", &[]),
        concat!(
            r#"<svg class="size-4 lucide lucide-house" xmlns="http://www.w3.org/2000/svg" width="24" height="24""#,
            r#" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round""#,
            r#" stroke-linejoin="round" aria-hidden="true">"#,
            r#"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8" />"#,
            r#"<path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></svg>"#,
        )
    );
}

#[test]
fn keyword_arguments_are_svg_attributes() {
    let svg = render(
        "trash",
        &[
            ("class", Value::from("size-3 text-red-600")),
            ("size", Value::from(16)),
            ("stroke_width", Value::from(2)),
            ("stroke", Value::from("red")),
            ("aria_hidden", Value::from(false)),
            ("aria_label", Value::from("Delete")),
            ("focusable", Value::from(true)),
            ("data_action", Value::from("click->chat#remove")),
        ],
    );

    assert!(
        svg.starts_with(r#"<svg class="size-3 text-red-600 lucide lucide-trash""#),
        "{svg}"
    );
    assert!(svg.contains(r#" width="16" height="16""#), "{svg}");
    assert!(svg.contains(r#" stroke="red" stroke-width="2""#), "{svg}");
    assert!(
        svg.contains(r#" aria-label="Delete" focusable data-action="click-&gt;chat#remove">"#),
        "{svg}"
    );
    assert!(!svg.contains("aria-hidden"), "{svg}");
}

#[test]
fn attribute_values_are_escaped() {
    let svg = render("x", &[("class", Value::from(r#""><script>"#))]);

    assert!(
        svg.starts_with(r#"<svg class="&quot;&gt;&lt;script&gt; lucide lucide-x""#),
        "{svg}"
    );
}

#[test]
fn an_unknown_icon_fails_the_render() {
    for name in ["no-such-icon", "../../Cargo", "House"] {
        let error = icon(name, Kwargs::from_iter(Vec::<(&str, Value)>::new())).unwrap_err();

        assert!(error.to_string().contains("no Lucide icon"), "{error}");
    }
}

#[laravel::test]
async fn pages_render_icons(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_html(r#"<svg class="size-[18px] text-foreground/80 shrink-0 lucide lucide-circle-help""#)
        .assert_see_html(r#"lucide lucide-panel-left""#);

    Ok(())
}
