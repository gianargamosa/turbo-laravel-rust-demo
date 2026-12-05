use app::models::{PrimaryRole, User};
use laravel::auth::VerificationEmail;
use laravel::mail;
use laravel::testing::prelude::*;

#[laravel::test]
async fn new_users_are_sent_to_onboarding_first(app: Application) -> laravel::Result<()> {
    let user = User::factory().not_onboarded().create().await?;

    for page in ["/chats", "/knowledge", "/settings"] {
        app.get(page)
            .acting_as(&user)
            .await
            .assert_redirect_to("/onboarding/name");
    }

    Ok(())
}

#[laravel::test]
async fn each_step_has_its_own_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().not_onboarded().create().await?;

    app.get("/onboarding/name")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_view_is("onboarding.name")
        .assert_see_html(&format!(r#"value="{}""#, user.name))
        .assert_see_html(r#"aria-valuenow="1""#);

    app.get("/onboarding/role")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_view_is("onboarding.role")
        .assert_see("What's your primary role?")
        .assert_see_html(r#"name="role" value="engineering""#)
        .assert_see("Founder or executive")
        .assert_see_html(r#"aria-valuenow="2""#);

    Ok(())
}

#[laravel::test]
async fn users_give_their_name_then_their_role(app: Application) -> laravel::Result<()> {
    let user = User::factory().not_onboarded().create().await?;

    app.put("/onboarding/name")
        .acting_as(&user)
        .form([("name", "  Grace Hopper ")])
        .await
        .assert_redirect_to("/onboarding/role");

    let user = User::find(user.id).await?.expect("the user");
    assert_eq!(user.name, "Grace Hopper");
    assert!(!user.is_onboarded());

    app.put("/onboarding/role")
        .acting_as(&user)
        .form([("role", "engineering")])
        .await
        .assert_redirect_to("/chats")
        .assert_session_has("notice", "You're all set, Grace Hopper.");

    let user = User::find(user.id).await?.expect("the user");
    assert_eq!(user.primary_role, Some(PrimaryRole::Engineering));
    assert!(user.is_onboarded());

    app.get("/chats").acting_as(&user).await.assert_redirect();
    assert_eq!(user.chats().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_name_and_a_known_role_are_required(app: Application) -> laravel::Result<()> {
    let user = User::factory().not_onboarded().create().await?;

    app.put("/onboarding/name")
        .acting_as(&user)
        .form([("name", "")])
        .await
        .assert_invalid(&["name"]);

    for role in ["", "astronaut"] {
        app.put("/onboarding/role")
            .acting_as(&user)
            .form([("role", role)])
            .await
            .assert_invalid(&["role"]);
    }

    assert!(!User::find(user.id).await?.expect("the user").is_onboarded());

    Ok(())
}

#[laravel::test]
async fn onboarding_comes_after_email_verification(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().not_onboarded().create().await?;

    app.get("/onboarding/name")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");

    Ok(())
}

#[laravel::test]
async fn sign_up_then_verify_then_onboard(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.post("/register")
        .form([
            ("email", "grace@example.com"),
            ("password", "correct horse battery"),
            ("password_confirmation", "correct horse battery"),
        ])
        .await
        .assert_redirect_to("/verify-email");
    let user = User::query()
        .filter(User::email.eq("grace@example.com"))
        .first()
        .await?
        .expect("the user");

    app.get("/chats")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");

    let link = mail.queued::<VerificationEmail>()[0].mailable().url.clone();
    app.get(link).acting_as(&user).await.assert_redirect();
    let user = User::find(user.id).await?.expect("the user");

    app.get("/chats")
        .acting_as(&user)
        .await
        .assert_redirect_to("/onboarding/name");
    app.get("/onboarding/name")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_html(r#"value="""#);

    app.put("/onboarding/name")
        .acting_as(&user)
        .form([("name", "Grace Hopper")])
        .await
        .assert_redirect_to("/onboarding/role");
    app.put("/onboarding/role")
        .acting_as(&user)
        .form([("role", "engineering")])
        .await
        .assert_redirect_to("/chats");

    let user = User::find(user.id).await?.expect("the user");
    app.get("/chats").acting_as(&user).await.assert_redirect();
    assert_eq!(user.chats().count().await?, 1);

    Ok(())
}
