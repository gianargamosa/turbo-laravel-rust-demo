pub mod messages;
pub mod model;
pub mod replies;

use laravel::prelude::*;
use laravel::view::View;

use crate::http::{flash, responses};
use crate::i18n::t;
use crate::models::{Chat, ChatPolicy, User};
use crate::services::assistant::Assistant;
use crate::services::chats;

/// Open the user's newest chat, or start their first one.
#[laravel::auth::page(home)]
pub async fn index(user: Authenticated<User>) -> laravel::Result<Redirect> {
    let chat = chats::latest_or_start(&user).await?;

    Ok(redirect!(show, &chat))
}

pub async fn store(user: Authenticated<User>) -> laravel::Result<Redirect> {
    let chat = chats::start(&user).await?;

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
