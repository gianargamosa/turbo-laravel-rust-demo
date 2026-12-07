use laravel::testing::prelude::*;

#[laravel::test]
async fn the_threat_detection_article_renders(app: Application) {
    app.get("/blog/threat-detection")
        .await
        .assert_ok()
        .assert_view_is("blog.show")
        .assert_see("AI threat detection for defense networks")
        .assert_see("8 min read")
        .assert_see_html("<h2>Humans decide. Always.</h2>")
        .assert_see_html(r#"data-controller="threat-terrain""#);
}

#[laravel::test]
async fn the_article_is_read_in_the_picked_language(app: Application) {
    app.get("/blog/threat-detection")
        .cookie("locale", "ko")
        .await
        .assert_see("국방 네트워크를 위한 AI 위협 탐지")
        .assert_see_html("<h2>결정은 언제나 사람이 합니다</h2>");
}

#[laravel::test]
async fn unknown_articles_are_not_found(app: Application) {
    app.get("/blog/missing").await.assert_not_found();
}

#[laravel::test]
async fn the_welcome_page_links_to_the_article(app: Application) {
    app.get("/")
        .await
        .assert_see_html(r#"/blog/threat-detection" "#)
        .assert_see("Threat Detection");
}
