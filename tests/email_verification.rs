use app::models::User;
use app::services::one_time_passwords::OneTimePasswordEmail;
use laravel::auth::{MustVerifyEmail, VerificationEmail};
use laravel::mail;
use laravel::testing::prelude::*;

#[laravel::test]
async fn signing_up_sends_a_verification_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.post("/register")
        .form([
            ("email", "ada@example.com"),
            ("password", "correct horse battery"),
            ("password_confirmation", "correct horse battery"),
        ])
        .await
        .assert_redirect_to("/verify-email");

    mail.assert_queued_where::<VerificationEmail>(|sent| sent.has_to("ada@example.com"));
    let email = &mail.queued::<VerificationEmail>()[0];
    let html = email.html().expect("an HTML body");
    assert!(html.contains("<h1>Verify your email address</h1>"), "{html}");
    assert!(html.contains("If the button doesn&#039;t work"), "{html}");
    assert!(html.contains(r#"class="button button-primary""#), "{html}");
    assert!(email.text().is_some_and(|text| text.contains("Verify email address")));

    Ok(())
}

#[laravel::test]
async fn unverified_users_are_asked_to_verify_before_using_the_app(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    for page in ["/chats", "/knowledge", "/settings"] {
        app.get(page).acting_as(&user).await.assert_redirect_to("/verify-email");
    }

    app.get("/verify-email")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_view_is("auth.verify_email")
        .assert_see(&user.email);

    Ok(())
}

#[laravel::test]
async fn users_verify_their_email_from_the_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/verify-email")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email")
        .assert_session_has("notice", "We've sent a new verification link to your email.");

    let link = mail.queued::<VerificationEmail>()[0].mailable().url.clone();
    app.get(link)
        .acting_as(&user)
        .await
        .assert_redirect_to("/chats")
        .assert_session_has("notice", "Your email is verified.");

    assert!(User::find(user.id).await?.expect("the user").has_verified_email());

    Ok(())
}

#[laravel::test]
async fn a_changed_link_goes_back_to_the_notice(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;
    app.post("/verify-email").acting_as(&user).await;

    let link = mail.queued::<VerificationEmail>()[0].mailable().url.clone();
    app.get(link.replace("signature=", "signature=0"))
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email")
        .assert_session_has(
            "notice",
            "That verification link has expired or is invalid. Send yourself a new one.",
        );

    assert!(!User::find(user.id).await?.expect("the user").has_verified_email());

    Ok(())
}

#[laravel::test]
async fn verified_users_skip_the_notice(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/verify-email")
        .acting_as(&user)
        .await
        .assert_redirect_to("/chats");

    Ok(())
}

#[laravel::test]
async fn changing_the_email_asks_to_verify_the_new_one(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.put("/settings/profile")
        .acting_as(&user)
        .form([
            ("name", user.name.as_str()),
            ("email", "new@example.com"),
            ("password", "password"),
        ])
        .await
        .assert_redirect();

    assert!(!User::find(user.id).await?.expect("the user").has_verified_email());
    mail.assert_queued_where::<VerificationEmail>(|sent| sent.has_to("new@example.com"));

    Ok(())
}

#[laravel::test]
async fn a_one_time_password_login_verifies_the_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    let requested = app
        .post("/one-time-password")
        .form([("email", user.email.as_str())])
        .await;
    let password = mail.queued::<OneTimePasswordEmail>()[0].mailable().password.clone();

    app.post("/one-time-password/enter")
        .with_cookies_from(&requested)
        .form([("one_time_password", password.as_str())])
        .await
        .assert_redirect_to("/chats")
        .assert_authenticated_as(&user);

    assert!(User::find(user.id).await?.expect("the user").has_verified_email());

    Ok(())
}
