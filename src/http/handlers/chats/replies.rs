use laravel::prelude::*;

use crate::http::responses::ReplyStream;
use crate::models::{Chat, ChatPolicy, Message, Role, User};
use crate::services::assistant::Assistant;

/// Stream the assistant's reply into the chat page. Only the request that claims the reply writes
/// it, since `<turbo-stream-source>` reconnects whenever a stream ends. A channel's replies are
/// written by the job that sends them, so the page never claims one.
pub async fn show(
    user: Authenticated<User>,
    assistant: Inject<Assistant>,
    chat: Chat,
    message: Message,
) -> laravel::Result<ReplyStream> {
    user.authorize(ChatPolicy::view, &chat).await?;

    if message.role != Role::Assistant || chat.channel_id.is_some() || !message.claim().await? {
        return ReplyStream::finished(chat, message);
    }

    let progress = assistant.write(&user, chat.clone(), message.clone());

    Ok(ReplyStream::writing(chat, message, progress))
}
