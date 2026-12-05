use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn settings_show_the_signed_in_account(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_view_is("settings.show")
        .assert_see(&user.name)
        .assert_see(&user.email)
        .assert_see("Update password")
        .assert_see_html(r#"name="current_password""#)
        .assert_see_html(r#"<input type="hidden" name="_method" value="PUT">"#)
        .assert_see_html(r#"data-profile-form-target="email" type="email""#)
        .assert_dont_see("provider");

    Ok(())
}

#[laravel::test]
async fn guests_cant_see_settings(app: Application) {
    app.get("/settings").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn users_change_their_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/password")
        .acting_as(&user)
        .form([
            ("current_password", "password"),
            ("password", "new-password"),
            ("password_confirmation", "new-password"),
        ])
        .await
        .assert_redirect_to("/settings")
        .assert_session_has("notice", "Password updated.");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "new-password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn changing_a_password_needs_the_current_one(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/password")
        .acting_as(&user)
        .form([
            ("current_password", "wrong"),
            ("password", "new-password"),
            ("password_confirmation", "new-password"),
        ])
        .await
        .assert_invalid(&["current_password"]);

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_new_password_must_be_confirmed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/password")
        .acting_as(&user)
        .form([
            ("current_password", "password"),
            ("password", "new-password"),
            ("password_confirmation", "different"),
        ])
        .await
        .assert_invalid(&["password"]);

    Ok(())
}

#[laravel::test]
async fn users_change_their_name_without_a_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/profile")
        .acting_as(&user)
        .form([
            ("_form", "profile"),
            ("name", "Ada King"),
            ("email", user.email.as_str()),
        ])
        .await
        .assert_redirect_to("/settings")
        .assert_session_has("notice", "Profile updated.");

    let user = User::find(user.id).await?.expect("the user");
    assert_eq!(user.name, "Ada King");
    assert!(user.email_verified_at.is_some());

    Ok(())
}

#[laravel::test]
async fn a_new_email_needs_the_current_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for password in [None, Some("wrong")] {
        let mut form = vec![
            ("_form", "profile"),
            ("name", user.name.as_str()),
            ("email", "new@example.com"),
        ];
        form.extend(password.map(|password| ("password", password)));

        app.put("/settings/profile")
            .acting_as(&user)
            .form(form)
            .await
            .assert_invalid_in("profile", &["password"]);
    }

    assert_eq!(User::find(user.id).await?.expect("the user").email, user.email);

    Ok(())
}

#[laravel::test]
async fn users_change_their_email_with_their_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/profile")
        .acting_as(&user)
        .form([
            ("_form", "profile"),
            ("name", user.name.as_str()),
            ("email", "New@Example.com"),
            ("password", "password"),
        ])
        .await
        .assert_redirect_to("/settings");

    let user = User::find(user.id).await?.expect("the user");
    assert_eq!(user.email, "new@example.com");
    assert!(user.email_verified_at.is_none());

    Ok(())
}

#[laravel::test]
async fn an_email_another_account_uses_is_taken(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    app.put("/settings/profile")
        .acting_as(&user)
        .form([
            ("_form", "profile"),
            ("name", user.name.as_str()),
            ("email", other.email.as_str()),
            ("password", "password"),
        ])
        .await
        .assert_invalid_in("profile", &["email"]);

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_reopens_the_dialog_with_the_error(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let failed = app
        .put("/settings/profile")
        .acting_as(&user)
        .form([
            ("_form", "profile"),
            ("name", user.name.as_str()),
            ("email", "new@example.com"),
            ("password", "wrong"),
        ])
        .await;

    app.get("/settings")
        .acting_as(&user)
        .with_cookies_from(&failed)
        .await
        .assert_see_html(r#"data-profile-form-open-value="true""#)
        .assert_see_html(r#"value="new@example.com""#)
        .assert_see("The password is incorrect.");

    Ok(())
}
