use app::i18n::{negotiate, template_function, translate};
use laravel::testing::prelude::*;
use serde_json::json;
use stencil::Value;

fn t(args: &[Value<'_>]) -> String {
    template_function(args).unwrap().to_text()
}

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

    assert_eq!(
        t(&[
            Value::from("onboarding.flash.done"),
            Value::owned(json!({ "name": "Ada" }))
        ]),
        "You're all set, Ada."
    );
}

#[test]
fn the_pipe_translates_keys_and_keeps_other_messages() {
    assert_eq!(
        t(&[Value::from("chats.errors.message_required")]),
        "Write a message or attach a file."
    );
    assert_eq!(
        t(&[Value::from("The title field is required.")]),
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
