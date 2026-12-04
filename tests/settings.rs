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
        .assert_dont_see("provider");

    Ok(())
}

#[laravel::test]
async fn guests_cant_see_settings(app: Application) {
    app.get("/settings").await.assert_redirect_to("/login");
}
