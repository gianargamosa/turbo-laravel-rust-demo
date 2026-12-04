pub mod messages;
pub mod replies;

use laravel::model::create;
use laravel::prelude::*;
use laravel::storage;
use laravel::view::View;

use crate::http::flash;
use crate::i18n::t;
use crate::models::{Channel, Chat, ChatPolicy, User};
use crate::services::assistant::Assistant;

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

    let messages = chat.conversation().await?;
    let channel = match chat.channel_id {
        Some(id) => Channel::find(id).await?,
        None => None,
    };
    let starters = match messages.is_empty() && channel.is_none() {
        true => Chat::starters().await?,
        false => Vec::new(),
    };

    Ok(view(
        "chats.show",
        data! {
            messages,
            starters,
            channel,
            providers => assistant.options(),
            provider => assistant.provider_for(&chat, &user),
            chat,
        },
    ))
}

pub async fn destroy(user: Authenticated<User>, chat: Chat) -> laravel::Result<Redirect> {
    user.authorize(ChatPolicy::delete, &chat).await?;

    let directory = Chat::directory(chat.id);
    chat.delete().await?;
    storage::default_disk()?.delete_directory(&directory).await?;

    Ok(redirect!(index).with(flash::NOTICE, t!("chats.flash.deleted")))
}
