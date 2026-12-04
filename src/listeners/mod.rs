use laravel::broadcast;
use laravel::event::{Event, listener};
use laravel::model::{Created, Deleted, Updated};
use laravel::view::data;
use turbo::{TurboStream, dom_id};

use crate::events::ExampleEvent;
use crate::i18n::t;
use crate::models::{Chat, Comment, Post};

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

#[listener]
pub async fn broadcast_created_chat(event: Event<Created<Chat>>) {
    TurboStream::prepend("sidebar_chats")
        .view("chats._sidebar_chat", data! { item => &event.model })
        .broadcast_to_others(sidebar(&event.model))
        .await;
}

#[listener]
pub async fn broadcast_updated_chat(event: Event<Updated<Chat>>) {
    let title = event
        .model
        .title
        .clone()
        .unwrap_or_else(|| t!("layout.sidebar.untitled_chat"));

    TurboStream::update(format!("{}_title", dom_id("chat", event.model.id)))
        .view("chats._text", data! { text => title })
        .broadcast_to_others(sidebar(&event.model))
        .await;
}

#[listener]
pub async fn broadcast_deleted_chat(event: Event<Deleted<Chat>>) {
    TurboStream::remove(format!("sidebar_{}", dom_id("chat", event.model.id)))
        .broadcast_to_others(sidebar(&event.model))
        .await;
}

/// The private channel the sidebars of a chat's owner listen on.
fn sidebar(chat: &Chat) -> broadcast::PendingChannel {
    broadcast::private(format!("users.{}.chats", chat.user_id))
}
