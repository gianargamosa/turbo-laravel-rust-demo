use laravel::testing::prelude::*;

#[laravel::test]
async fn the_welcome_page_renders(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_view_is("welcome")
        .assert_see_html(r#"src="/images/synopsis.svg""#)
        .assert_dont_see("Documentation");
}

#[laravel::test]
async fn missing_pages_render_the_error_view(app: Application) {
    app.get("/missing")
        .await
        .assert_not_found()
        .assert_see_html("<title>404 - ");
}

#[laravel::test]
async fn frame_requests_render_without_the_page_assets(app: Application) {
    app.get("/")
        .header("turbo-frame", "content")
        .await
        .assert_ok()
        .assert_see_html(r#"<meta name="csrf-token""#)
        .assert_dont_see_html("fonts.bunny.net");

    app.get("/").await.assert_see_html("fonts.bunny.net");
}
