use laravel::prelude::*;
use turbo::{Selector, TurboStream};

use crate::http::{forms, responses};
use crate::models::{Chat, User};
use crate::services::assistant::Assistant;
use crate::services::chats::{self, NewMessage};

/// Ask a question with the provider picked in the composer, and add the assistant's reply to the
/// page, empty until it streams in.
pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    assistant: Inject<Assistant>,
    mut chat: Chat,
    request: Request,
) -> laravel::Result<Response> {
    let message: NewMessage =
        forms::validate(&request, async || responses::chat_page(&user, &assistant, &chat).await).await?;
    let asked = chats::ask(&assistant, &mut user, &mut chat, message).await?;

    if !turbo::wants_stream(&request) {
        return Ok(redirect!(super::show, &chat).into_response());
    }

    let mut streams = turbo::streams([
        TurboStream::append("messages").view("chats._message", data! { chat => &chat, message => asked.question }),
        TurboStream::append("messages").view("chats._message", data! { chat => &chat, message => asked.reply }),
        TurboStream::replace("new_message").view(
            "chats._form",
            data! { providers => assistant.options(), provider => asked.provider, chat => &chat },
        ),
    ]);

    if asked.named {
        let titles = Selector::new(format!("#chat_title, #{}_title", turbo::dom_id("chat", chat.id)));
        streams.extend([TurboStream::update(titles).view("chats._text", data! { text => &chat.title })]);
    }

    Ok(streams.into_response())
}
