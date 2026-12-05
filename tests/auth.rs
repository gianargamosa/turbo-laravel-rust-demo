use app::models::User;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_are_sent_to_sign_in(app: Application) {
    app.get("/chats").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn the_sign_in_page_renders(app: Application) {
    app.get("/login")
        .await
        .assert_ok()
        .assert_view_is("auth.login")
        .assert_see_html(r#"name="remember""#);
}

#[laravel::test]
async fn users_sign_in_and_land_on_their_chats(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { email: "ada@example.com", password: "password" }).await?;

    let response = app
        .post("/login")
        .form([("email", "Ada@Example.com"), ("password", "password")])
        .await;

    response.assert_redirect_to("/chats").assert_authenticated_as(&user);
    let chat = user.chats().first().await?;
    app.get("/chats").with_cookies_from(&response).await.assert_redirect();
    assert!(chat.is_none(), "no chat before landing");
    assert_eq!(user.chats().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn signing_in_returns_to_the_page_asked_for(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { password: "password" }).await?;

    let visit = app.get("/chats/42").await;
    visit.assert_redirect_to("/login");

    app.post("/login")
        .with_cookies_from(&visit)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/chats/42");

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_is_rejected(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { password: "password" }).await?;

    let failed = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "wrong")])
        .await;

    failed.assert_invalid(&["email"]).assert_guest();
    app.get("/login")
        .with_cookies_from(&failed)
        .await
        .assert_see_html(r#"role="alert""#)
        .assert_see("These credentials do not match our records.")
        .assert_dont_see_html(r#"id="email_error""#);

    Ok(())
}

#[laravel::test]
async fn sign_in_is_throttled_after_five_failures(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { password: "password" }).await?;

    for _ in 0..5 {
        app.post("/login")
            .form([("email", user.email.as_str()), ("password", "wrong")])
            .await
            .assert_invalid(&["email"]);
    }

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_status(429)
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn signed_in_users_skip_the_guest_pages(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/login").acting_as(&user).await.assert_redirect_to("/chats");
    app.get("/register").acting_as(&user).await.assert_redirect_to("/chats");

    Ok(())
}

#[laravel::test]
async fn people_register_and_are_signed_in(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/register")
        .form([
            ("email", "Ada@Example.com"),
            ("password", "correct horse battery"),
            ("password_confirmation", "correct horse battery"),
        ])
        .await;

    let user = User::query()
        .filter(User::email.eq("ada@example.com"))
        .first()
        .await?
        .expect("the user");
    assert_eq!(user.name, "");
    response
        .assert_redirect_to("/verify-email")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn registration_asks_only_for_an_email_and_a_password(app: Application) {
    app.get("/register")
        .await
        .assert_ok()
        .assert_see_html(r#"name="email""#)
        .assert_see_html(r#"name="password""#)
        .assert_see_html(r#"name="password_confirmation""#)
        .assert_dont_see_html(r#"name="name""#);
}

#[laravel::test]
async fn registration_needs_a_new_email_and_a_confirmed_password(app: Application) -> laravel::Result<()> {
    create!(User::factory() { email: "ada@example.com" }).await?;

    app.post("/register")
        .form([
            ("email", "ada@example.com"),
            ("password", "short"),
            ("password_confirmation", "different"),
        ])
        .await
        .assert_invalid(&["email", "password"])
        .assert_guest();

    assert_eq!(User::query().get().await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn users_sign_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/logout")
        .acting_as(&user)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}
