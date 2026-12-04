use app::http::handlers::posts;
use app::models::{Comment, Post};
use laravel::broadcast;
use laravel::testing::prelude::*;
use turbo::testing::TurboRequests;

#[laravel::test]
async fn a_post_shows_its_comments(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;
    let comment = Comment::factory().for_(Comment::post, &post).create().await?;
    let other = Comment::factory().create().await?;

    app.get(&route!(posts::show, &post)?)
        .await
        .assert_ok()
        .assert_see(&comment.body)
        .assert_dont_see(&other.body)
        .assert_see_html(&format!(r#"channel="posts.{}""#, post.id));

    Ok(())
}

#[laravel::test]
async fn commenting_appends_the_comment_and_resets_the_form(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    let response = app
        .post(&route!(posts::comments::store, &post)?)
        .turbo()
        .in_turbo_frame("new_comment")
        .form([("body", "First!")])
        .await;

    let comment = Comment::query().first_or_fail().await?;

    response
        .assert_ok()
        .assert_see_html(r#"<turbo-stream action="append" target="comments">"#)
        .assert_see_html(&format!(r#"<div id="comment_{}""#, comment.id))
        .assert_see_html(r#"<turbo-stream action="replace" target="new_comment">"#);

    assert_eq!((comment.post_id, comment.body.as_str()), (post.id, "First!"));

    Ok(())
}

#[laravel::test]
async fn blank_comments_re_render_the_form_with_errors(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    app.post(&route!(posts::comments::store, &post)?)
        .turbo()
        .in_turbo_frame("new_comment")
        .form([("body", "")])
        .await
        .assert_status(422)
        .assert_see_html(r#"<turbo-frame id="new_comment">"#)
        .assert_see_html("text-destructive");

    app.assert_database_count("comments", 0).await;

    Ok(())
}

#[laravel::test]
async fn the_comment_form_counts_up_to_the_validated_limit(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    app.get(&route!(posts::show, &post)?)
        .await
        .assert_see_html(r#"data-controller="comment-form""#)
        .assert_see_html(r#"data-comment-form-max-value="2000""#);

    app.post(&route!(posts::comments::store, &post)?)
        .turbo()
        .in_turbo_frame("new_comment")
        .form([("body", "a".repeat(2001))])
        .await
        .assert_status(422)
        .assert_see_html(r#"data-comment-form-max-value="2000""#);

    app.post(&route!(posts::comments::store, &post)?)
        .turbo()
        .in_turbo_frame("new_comment")
        .form([("body", "a".repeat(2000))])
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn deleting_a_comment_removes_it_in_place(app: Application) -> laravel::Result<()> {
    let comment = Comment::factory().create().await?;
    let post = Post::find_or_fail(comment.post_id).await?;

    app.delete(&route!(posts::comments::destroy, &post, &comment)?)
        .turbo()
        .await
        .assert_ok()
        .assert_see_html(&format!(
            r#"<turbo-stream action="remove" target="comment_{}">"#,
            comment.id
        ));

    app.assert_model_missing(&comment).await;

    Ok(())
}

#[laravel::test]
async fn comments_from_another_post_cannot_be_deleted(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;
    let comment = Comment::factory().create().await?;

    app.delete(format!("/posts/{}/comments/{}", post.id, comment.id))
        .await
        .assert_not_found();

    app.assert_model_exists(&comment).await;

    Ok(())
}

#[laravel::test]
async fn new_comments_are_broadcast_to_the_posts_viewers(_app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();
    let post = Post::factory().create().await?;

    let comment = Comment::factory().for_(Comment::post, &post).create().await?;

    let records = broadcasts.broadcast_named(turbo::BROADCAST_EVENT);
    let message = records.last().unwrap();

    assert_eq!(message.channels, [format!("posts.{}", post.id)]);
    assert!(
        message.payload["message"]
            .as_str()
            .unwrap()
            .contains(&format!(r#"<div id="comment_{}""#, comment.id))
    );
    assert!(!message.payload["message"].as_str().unwrap().contains("_token"));

    Ok(())
}

#[laravel::test]
async fn a_bad_socket_id_never_fails_a_saved_comment(app: Application) -> laravel::Result<()> {
    let post = Post::factory().create().await?;

    app.post(&route!(posts::comments::store, &post)?)
        .turbo()
        .in_turbo_frame("new_comment")
        .header("x-socket-id", "undefined")
        .form([("body", "Still here")])
        .await
        .assert_ok()
        .assert_see_html(r#"<turbo-stream action="append" target="comments">"#);

    Ok(())
}
