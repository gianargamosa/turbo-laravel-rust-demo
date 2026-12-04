use app::http::handlers::posts;
use app::models::Post;
use laravel::broadcast;
use laravel::testing::prelude::*;
use turbo::testing::TurboRequests;

#[laravel::test]
async fn posts_are_listed_newest_first(app: Application) -> laravel::Result<()> {
    let older = Post::factory().create().await?;
    let newer = Post::factory().create().await?;

    app.get("/posts")
        .await
        .assert_ok()
        .assert_view_is("posts.index")
        .assert_see_in_order(&[&newer.title, &older.title])
        .assert_see_html(r#"<turbo-frame id="new_post"></turbo-frame>"#);

    Ok(())
}

#[laravel::test]
async fn creating_from_the_inline_frame_streams_the_new_post(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/posts")
        .turbo()
        .in_turbo_frame("new_post")
        .form([("title", "Hello Turbo"), ("body", "Streams are neat.")])
        .await;

    let post = Post::query().first_or_fail().await?;

    response
        .assert_ok()
        .assert_header("content-type", turbo::STREAM_FORMAT)
        .assert_see_html(r#"<turbo-stream action="prepend" target="posts">"#)
        .assert_see_html(&format!(r#"<turbo-frame id="post_{}">"#, post.id))
        .assert_see_html(r#"<turbo-stream action="update" target="new_post"><template></template></turbo-stream>"#);

    assert_eq!(post.title, "Hello Turbo");

    Ok(())
}

#[laravel::test]
async fn creating_from_the_full_page_redirects_to_the_post(app: Application) -> laravel::Result<()> {
    let response = app
        .post("/posts")
        .turbo()
        .form([("title", "Hello"), ("body", "World")])
        .await;

    let post = Post::query().first_or_fail().await?;

    response
        .assert_status(303)
        .assert_redirect_to(route!(posts::show, &post)?);

    Ok(())
}

#[laravel::test]
async fn invalid_posts_re_render_the_form_in_place(app: Application) {
    app.post("/posts")
        .turbo()
        .in_turbo_frame("new_post")
        .form([("title", ""), ("body", "")])
        .await
        .assert_status(422)
        .assert_see_html(r#"<turbo-frame id="new_post""#)
        .assert_see_html("text-destructive");

    app.assert_database_count("posts", 0).await;
}

#[laravel::test]
async fn editing_inline_replaces_the_post_frame(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    app.patch(&route!(posts::update, &post)?)
        .turbo()
        .in_turbo_frame(turbo::dom_id("post", post.id))
        .form([("title", "Updated title"), ("body", "Updated body")])
        .await
        .assert_ok()
        .assert_see_html(&format!(r#"<turbo-stream action="replace" target="post_{}">"#, post.id))
        .assert_see("Updated title");

    app.assert_database_has("posts", json!({ "id": post.id, "title": "Updated title" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_post_redirects_to_the_index(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    app.delete(&route!(posts::destroy, &post)?)
        .turbo()
        .await
        .assert_status(303)
        .assert_redirect_to(route!(posts::index)?);

    app.assert_model_missing(&post).await;

    Ok(())
}

#[laravel::test]
async fn post_changes_are_broadcast_to_other_viewers(_app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();

    let post = Post::factory().create().await?;
    let id = post.id;
    post.delete().await?;

    let records = broadcasts.broadcast_named(turbo::BROADCAST_EVENT);

    assert_eq!(records.len(), 2);
    assert_eq!(records[0].channels, ["posts"]);
    assert!(
        records[0].payload["message"]
            .as_str()
            .unwrap()
            .contains(r#"action="prepend" target="posts""#)
    );
    assert!(
        records[1].payload["message"]
            .as_str()
            .unwrap()
            .contains(&format!(r#"action="remove" target="post_{id}""#))
    );

    Ok(())
}

#[laravel::test]
async fn a_bad_socket_id_never_fails_a_saved_post(app: Application) {
    app.post("/posts")
        .turbo()
        .in_turbo_frame("new_post")
        .header("x-socket-id", "undefined")
        .form([
            ("title", "Still saved"),
            ("body", "Broadcast problems are reported, not raised."),
        ])
        .await
        .assert_ok()
        .assert_header("content-type", turbo::STREAM_FORMAT);

    app.assert_database_count("posts", 1).await;
}

#[laravel::test]
async fn an_invalid_edit_shows_the_form_again_with_what_was_typed(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    app.put(format!("/posts/{}", post.id))
        .turbo()
        .form([("title", ""), ("body", "A new body")])
        .await
        .assert_status(422)
        .assert_view_is("posts.edit")
        .assert_see("The title field is required.")
        .assert_see("A new body")
        .assert_nothing_reported();

    Ok(())
}
