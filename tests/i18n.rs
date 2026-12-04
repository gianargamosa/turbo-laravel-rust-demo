use app::i18n::{negotiate, template_filter, template_function, translate};
use laravel::testing::prelude::*;
use laravel::view::minijinja::Value;
use laravel::view::minijinja::value::Kwargs;

#[test]
fn the_browser_s_first_language_the_app_has_wins() {
    assert_eq!(negotiate("en-US,en;q=0.9"), "en");
    assert_eq!(negotiate("en-GB"), "en");
    assert_eq!(negotiate("fr-FR,fr;q=0.9,en;q=0.8"), "en");
}

#[test]
fn a_language_the_app_doesn_t_have_falls_back_to_english() {
    assert_eq!(negotiate("fr-FR,de;q=0.5"), "en");
    assert_eq!(negotiate(""), "en");
}

#[test]
fn messages_fill_in_their_placeholders() {
    assert_eq!(
        translate("auth.flash.welcome_back", &[("name", "Ada".into())]),
        "Welcome back, Ada."
    );

    let kwargs = Kwargs::from_iter([("name", Value::from("Ada"))]);
    assert_eq!(
        template_function("auth.flash.welcome", kwargs).unwrap(),
        "Welcome, Ada! Your account is ready."
    );
}

#[test]
fn the_filter_translates_keys_and_keeps_other_messages() {
    assert_eq!(
        template_filter("chats.errors.message_required".into()),
        "Write a message or attach a file."
    );
    assert_eq!(
        template_filter("The title field is required.".into()),
        "The title field is required."
    );
}

#[laravel::test]
async fn pages_declare_the_negotiated_language(app: Application) {
    app.get("/login")
        .header("accept-language", "en-US,en;q=0.9")
        .await
        .assert_ok()
        .assert_see_html(r#"<html lang="en">"#);
}
