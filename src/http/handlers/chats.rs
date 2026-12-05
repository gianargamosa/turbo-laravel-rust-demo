pub mod messages;
pub mod replies;

use laravel::model::create;
use laravel::prelude::*;
use laravel::view::View;

use crate::http::{flash, responses};
use crate::i18n::t;
use crate::models::{Chat, ChatPolicy, User};
use crate::services::assistant::Assistant;
use crate::services::chats;

/// Open the user's newest chat, or offer to start one.
#[laravel::auth::page(home)]
pub async fn index(user: Authenticated<User>) -> laravel::Result<Response> {
    match user.chats().order_by(Chat::id.desc()).first().await? {
        Some(chat) => Ok(redirect!(show, &chat).into_response()),
        None => Ok(view("chats.index", ()).into_response()),
    }
}

pub async fn store(user: Authenticated<User>) -> laravel::Result<Redirect> {
    let chat = create!(Chat {
        user: &*user,
        title: None::<String>,
    })
    .await?;

    Ok(redirect!(show, &chat))
}

pub async fn show(user: Authenticated<User>, assistant: Inject<Assistant>, chat: Chat) -> laravel::Result<View> {
    user.authorize(ChatPolicy::view, &chat).await?;

    responses::chat_page(&user, &assistant, &chat).await
}

pub async fn destroy(user: Authenticated<User>, chat: Chat) -> laravel::Result<Redirect> {
    user.authorize(ChatPolicy::delete, &chat).await?;

    chats::remove(chat).await?;

    Ok(redirect!(index).with(flash::NOTICE, t!("chats.flash.deleted")))
}
