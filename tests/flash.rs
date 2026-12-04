use app::models::{Chat, Comment, Post, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;
use turbo::testing::TurboRequests;

#[laravel::test]
async fn pages_show_a_flashed_notice_as_a_toast(app: Application) {
    app.get("/posts")
        .with_session(json!({ "notice": "Post deleted." }))
        .await
        .assert_ok()
        .assert_see_html(r#"<div id="flash""#)
        .assert_see_html(r#"role="status""#)
        .assert_see_html(r#"data-controller="flash""#)
        .assert_see_html("data-turbo-temporary")
        .assert_see("Post deleted.");
}

#[laravel::test]
async fn pages_show_a_flashed_alert(app: Application) {
    app.get("/posts")
        .with_session(json!({ "alert": "Something went wrong." }))
        .await
        .assert_ok()
        .assert_see_html(r#"role="alert""#)
        .assert_see("Something went wrong.");
}

#[laravel::test]
async fn without_a_flash_there_is_no_toast(app: Application) {
    app.get("/posts")
        .await
        .assert_ok()
        .assert_see_html(r#"<div id="flash""#)
        .assert_dont_see_html(r#"data-controller="flash""#);
}

#[laravel::test]
async fn flashed_messages_are_escaped(app: Application) {
    app.get("/posts")
        .with_session(json!({ "notice": "<b>Bold</b>" }))
        .await
        .assert_dont_see_html("<b>Bold</b>")
        .assert_see_html("&lt;b&gt;Bold&lt;/b&gt;");
}

#[laravel::test]
async fn redirects_flash_what_happened(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    app.delete(format!("/posts/{}", post.id))
        .await
        .assert_redirect_to("/posts")
        .assert_session_has("notice", "Post deleted.");

    app.post("/posts")
        .form([("title", "Hello"), ("body", "World")])
        .await
        .assert_session_has("notice", "Post created.");

    Ok(())
}

#[laravel::test]
async fn turbo_streams_add_the_toast_in_place(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;
    let comment = create!(Comment {
        post: &post,
        body: "First!"
    })
    .await?;

    app.post("/posts")
        .turbo()
        .in_turbo_frame("new_post")
        .form([("title", "Hello"), ("body", "World")])
        .await
        .assert_see_html(r#"<turbo-stream action="append" target="flash">"#)
        .assert_see("Post created.")
        .assert_session_missing("notice");

    app.delete(format!("/posts/{}/comments/{}", post.id, comment.id))
        .turbo()
        .await
        .assert_see_html(r#"<turbo-stream action="remove" target="comment_"#)
        .assert_see_html(r#"<turbo-stream action="append" target="flash">"#)
        .assert_see("Comment deleted.");

    Ok(())
}

#[laravel::test]
async fn signing_in_out_and_deleting_chats_say_so(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { name: "Ada", password: "password" }).await?;
    let chat = create!(Chat {
        user: &user,
        title: None::<String>
    })
    .await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_session_has("notice", "Welcome back, Ada.");

    app.delete(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_session_has("notice", "Chat deleted.");

    app.post("/logout")
        .acting_as(&user)
        .await
        .assert_session_has("notice", "You've signed out.");

    Ok(())
}
