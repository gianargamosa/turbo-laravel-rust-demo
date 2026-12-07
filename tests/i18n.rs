use app::i18n::{negotiate, template_function, translate};
use laravel::testing::prelude::*;
use nang::Value;
use serde_json::json;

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
        .assert_see_html(r#"<html lang="en">"#)
        .assert_dont_see_html("pretendard");
}

#[laravel::test]
async fn korean_browsers_get_korean_pages(app: Application) {
    assert_eq!(negotiate("ko-KR,ko;q=0.9,en;q=0.8"), "ko");

    app.get("/login")
        .header("accept-language", "ko-KR,ko;q=0.9")
        .await
        .assert_ok()
        .assert_see_html(r#"<html lang="ko">"#)
        .assert_see("계정에 로그인")
        .assert_see_html("pretendardvariable-dynamic-subset")
        .assert_see("개인정보 처리방침");
}

#[laravel::test]
async fn the_switcher_keeps_the_picked_language(app: Application) {
    app.put("/locale")
        .header("referer", "/")
        .form([("locale", "ko")])
        .await
        .assert_redirect_to("/")
        .assert_cookie("locale", "ko");

    app.get("/")
        .header("accept-language", "en-US")
        .cookie("locale", "ko")
        .await
        .assert_see_html(r#"<html lang="ko">"#)
        .assert_see_html(r#"value="ko" lang="ko" role="menuitemradio" aria-checked="true""#);
}

#[laravel::test]
async fn the_switcher_only_takes_languages_the_app_has(app: Application) {
    app.put("/locale")
        .form([("locale", "fr")])
        .await
        .assert_invalid(&["locale"]);

    app.get("/")
        .cookie("locale", "fr")
        .await
        .assert_see_html(r#"<html lang="en">"#);
}
