use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_can_read_the_privacy_policy(app: Application) {
    app.get("/privacy")
        .await
        .assert_ok()
        .assert_view_is("legal.privacy")
        .assert_see("Privacy Policy")
        .assert_see("AI providers");
}

#[laravel::test]
async fn guests_can_read_the_terms(app: Application) {
    app.get("/terms")
        .await
        .assert_ok()
        .assert_view_is("legal.terms")
        .assert_see("Terms of Service")
        .assert_see("Acceptable use");
}

#[laravel::test]
async fn public_pages_link_to_them_with_the_copyright(app: Application) {
    for page in ["/", "/login", "/register", "/privacy", "/terms"] {
        app.get(page)
            .await
            .assert_see_html(r#"/privacy" "#)
            .assert_see_html(r#"/terms" "#)
            .assert_see("© 20")
            .assert_see("Rework Technologies Inc.");
    }
}
