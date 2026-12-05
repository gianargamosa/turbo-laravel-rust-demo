use app::models::User;
use laravel::auth::ResetPasswordEmail;
use laravel::mail;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_login_page_links_to_the_forgot_password_page(app: Application) {
    app.get("/login")
        .await
        .assert_see("Forgot your password?")
        .assert_see_html("/forgot-password\"");
    app.get("/forgot-password")
        .await
        .assert_ok()
        .assert_view_is("auth.forgot_password");
}

#[laravel::test]
async fn users_reset_a_forgotten_password(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect_to("/forgot-password")
        .assert_session_has(
            "notice",
            "If that email has an account, we've sent it a password reset link.",
        );

    let emails = mail.queued::<ResetPasswordEmail>();
    let token = emails[0].mailable().token.clone();
    let html = emails[0].html().expect("an HTML body");
    assert!(html.contains("<h1>Reset your password</h1>"), "{html}");
    assert!(html.contains(&token), "the email links to the reset page");

    app.get(format!("/reset-password/{token}?email={}", user.email))
        .await
        .assert_ok()
        .assert_view_is("auth.reset_password")
        .assert_see_html(&format!(r#"value="{}""#, user.email));

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "new-password"),
            ("password_confirmation", "new-password"),
        ])
        .await
        .assert_redirect_to("/login")
        .assert_session_has("notice", "Your password has been reset. Log in with your new password.");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "new-password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn unknown_emails_get_the_same_notice_and_no_email(app: Application) {
    let mail = mail::fake();

    app.post("/forgot-password")
        .form([("email", "nobody@example.com")])
        .await
        .assert_redirect_to("/forgot-password")
        .assert_session_has(
            "notice",
            "If that email has an account, we've sent it a password reset link.",
        );

    assert!(mail.queued::<ResetPasswordEmail>().is_empty());
}

#[laravel::test]
async fn an_invalid_token_doesnt_reset_the_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/reset-password")
        .form([
            ("token", "forged"),
            ("email", user.email.as_str()),
            ("password", "new-password"),
            ("password_confirmation", "new-password"),
        ])
        .await
        .assert_invalid(&["email"]);

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn signed_in_users_skip_the_reset_pages(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/forgot-password")
        .acting_as(&user)
        .await
        .assert_redirect_to("/chats");

    Ok(())
}
