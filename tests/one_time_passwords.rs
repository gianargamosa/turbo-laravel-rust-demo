use app::models::User;
use app::services::one_time_passwords::OneTimePasswordEmail;
use laravel::mail::{self, MailFake};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const SENT: &str = "If that email has an account, we've sent it a one-time password.";

/// Ask for a one-time password for `email`, returning the response whose session holds the
/// pending login.
async fn request(app: &Application, email: &str) -> TestResponse {
    let response = app.post("/one-time-password").form([("email", email)]).await;
    response
        .assert_redirect_to("/one-time-password/enter")
        .assert_session_has("notice", SENT);

    response
}

fn last_password(mail: &MailFake) -> String {
    mail.queued::<OneTimePasswordEmail>()
        .last()
        .expect("a one-time password email")
        .mailable()
        .password
        .clone()
}

fn wrong(password: &str) -> &'static str {
    if password == "000000" { "111111" } else { "000000" }
}

#[laravel::test]
async fn the_login_page_offers_a_one_time_password(app: Application) {
    app.get("/login")
        .await
        .assert_see("Email me a one-time password instead");
    app.get("/one-time-password")
        .await
        .assert_ok()
        .assert_view_is("auth.one_time_password")
        .assert_dont_see_html(r#"name="one_time_password""#);
}

#[laravel::test]
async fn users_log_in_with_an_emailed_one_time_password(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    let requested = request(&app, &user.email).await;
    let password = last_password(&mail);

    assert_eq!(password.len(), 6);
    assert!(password.chars().all(|c| c.is_ascii_digit()));
    mail.assert_queued_where::<OneTimePasswordEmail>(|sent| {
        sent.has_to(&user.email) && sent.html().is_some_and(|html| html.contains(&password))
    });

    app.get("/one-time-password/enter")
        .with_cookies_from(&requested)
        .await
        .assert_ok()
        .assert_view_is("auth.enter_one_time_password")
        .assert_see_html(r#"name="one_time_password""#)
        .assert_see_html(r#"aria-label="Digit 6 of 6""#)
        .assert_dont_see(&user.email)
        .assert_dont_see_html(r#"name="remember""#)
        .assert_see("Resend code in 60s");

    app.post("/one-time-password/enter")
        .with_cookies_from(&requested)
        .form([("one_time_password", password.as_str())])
        .await
        .assert_redirect_to("/chats")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn the_one_time_password_is_asked_for_only_after_an_email(app: Application) {
    app.get("/one-time-password/enter")
        .await
        .assert_redirect_to("/one-time-password");
}

#[laravel::test]
async fn a_one_time_password_works_only_once(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;
    let requested = request(&app, &user.email).await;
    let password = last_password(&mail);

    app.post("/one-time-password/enter")
        .with_cookies_from(&requested)
        .form([("one_time_password", password.as_str())])
        .await
        .assert_authenticated_as(&user);

    app.post("/one-time-password/enter")
        .with_cookies_from(&requested)
        .form([("one_time_password", password.as_str())])
        .await
        .assert_invalid(&["one_time_password"]);

    Ok(())
}

#[laravel::test]
async fn too_many_wrong_guesses_use_it_up(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;
    let requested = request(&app, &user.email).await;
    let password = last_password(&mail);

    for _ in 0..5 {
        app.post("/one-time-password/enter")
            .with_cookies_from(&requested)
            .form([("one_time_password", wrong(&password))])
            .await
            .assert_invalid(&["one_time_password"])
            .assert_guest();
    }

    app.post("/one-time-password/enter")
        .with_cookies_from(&requested)
        .form([("one_time_password", password.as_str())])
        .await
        .assert_invalid(&["one_time_password"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn another_one_time_password_waits_a_minute(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;
    let requested = request(&app, &user.email).await;

    app.post("/one-time-password/resend")
        .with_cookies_from(&requested)
        .await
        .assert_redirect_to("/one-time-password/enter");
    request(&app, &user.email).await;

    mail.assert_queued_times::<OneTimePasswordEmail>(1);

    Ok(())
}

#[laravel::test]
async fn unknown_emails_go_on_the_same_way_without_an_email(app: Application) {
    let mail = mail::fake();

    let requested = request(&app, "nobody@example.com").await;
    app.get("/one-time-password/enter")
        .with_cookies_from(&requested)
        .await
        .assert_ok()
        .assert_view_is("auth.enter_one_time_password");

    assert!(mail.queued::<OneTimePasswordEmail>().is_empty());
}
