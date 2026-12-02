use laravel::broadcast;
use laravel::event::{Event, listener};
use laravel::model::{Created, Deleted, Updated};
use laravel::view::data;
use turbo::{TurboStream, dom_id};

use crate::events::ExampleEvent;
use crate::models::{Comment, Post};

#[listener]
pub async fn handle_example(event: Event<ExampleEvent>) {
    tracing::info!(id = event.id, "Example event received");
}

#[listener]
pub async fn broadcast_created_post(event: Event<Created<Post>>) {
    TurboStream::prepend("posts")
        .view("posts._post", data! { post => &event.model })
        .broadcast_to_others(broadcast::public("posts"))
        .await;
}

#[listener]
pub async fn broadcast_updated_post(event: Event<Updated<Post>>) {
    TurboStream::replace(dom_id("post", event.model.id))
        .view("posts._post", data! { post => &event.model })
        .broadcast_to_others(broadcast::public("posts"))
        .await;
}

#[listener]
pub async fn broadcast_deleted_post(event: Event<Deleted<Post>>) {
    TurboStream::remove(dom_id("post", event.model.id))
        .broadcast_to_others(broadcast::public("posts"))
        .await;
}

#[listener]
pub async fn broadcast_created_comment(event: Event<Created<Comment>>) -> laravel::Result<()> {
    let comment = &event.model;
    let post = Post::find_or_fail(comment.post_id).await?;

    TurboStream::append("comments")
        .view("posts.comments._comment", data! { post, comment })
        .broadcast_to_others(broadcast::public(format!("posts.{}", comment.post_id)))
        .await;

    Ok(())
}

#[listener]
pub async fn broadcast_deleted_comment(event: Event<Deleted<Comment>>) {
    TurboStream::remove(dom_id("comment", event.model.id))
        .broadcast_to_others(broadcast::public(format!("posts.{}", event.model.post_id)))
        .await;
}
