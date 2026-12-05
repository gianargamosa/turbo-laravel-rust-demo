//! Responses of the app's own, as the responses guide describes: types that build a kind of
//! response so the handlers that return them stay short.

use std::pin::pin;

use laravel::http::sse::{Event, EventStream};
use laravel::prelude::*;
use laravel::stream::{Stream, TryStreamExt};
use laravel::view::{IntoViewData, View};
use turbo::TurboStream;

use crate::agents;
use crate::models::{Channel, Chat, Message, User};
use crate::services::assistant::Assistant;
use crate::services::assistant::Progress;

/// A chat's page: its messages, the composer, and questions to start an empty chat with.
pub async fn chat_page(user: &User, assistant: &Assistant, chat: &Chat) -> laravel::Result<View> {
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
            provider => assistant.provider_for(chat, user),
            chat,
        },
    ))
}

/// An assistant's reply, streamed into its chat page as Turbo Streams sent as server-sent events.
/// `<turbo-stream-source>` applies each as it arrives.
///
/// The source reconnects whenever a stream ends, so the stream never sends `</stream>`. Instead,
/// its last event replaces the message, which takes the source off the page.
pub struct ReplyStream(EventStream);

impl ReplyStream {
    /// Stream the reply as `progress` writes it: its text, its tool calls as steps that tick off,
    /// then the finished message in place of the streaming one.
    ///
    /// This is a channel, rather than `EventStream::new`, because a channel's producer runs as its
    /// own task. When the reader leaves, the reply still finishes and is saved for their return.
    pub fn writing(
        chat: Chat,
        message: Message,
        progress: impl Stream<Item = laravel::Result<Progress>> + Send + 'static,
    ) -> Self {
        Self(EventStream::channel(async move |sender| {
            let mut progress = pin!(progress);
            let mut text = String::new();

            while let Some(update) = progress.try_next().await? {
                let stream = match update {
                    // Markdown can't be rendered a piece at a time, since a later piece may close
                    // an earlier one's list or code block, so the reply so far is rendered again.
                    Progress::Text(delta) => {
                        text.push_str(&delta);
                        TurboStream::update(format!("{}_content", message_id(&message)))
                            .view("chats._markdown", data! { text => &text })
                    }
                    Progress::Calling(call) => TurboStream::append(format!("{}_steps", message_id(&message)))
                        .view("chats._step", step(&message, &call, None)),
                    Progress::Called(call, result) => TurboStream::replace(step_id(&message, &call))
                        .view("chats._step", step(&message, &call, Some(&result))),
                    Progress::Cited(citation) => TurboStream::append(format!("{}_citations", message_id(&message)))
                        .view("chats._citation", data! { citation }),
                    Progress::Finished(message) => replace(&chat, &message),
                };

                let _ = sender.send(Event::message(stream.render()?)).await;
            }

            Ok(())
        }))
    }

    /// The stream for a reply someone else is writing, or has written. A finished reply replaces
    /// its message. Otherwise the stream ends empty, and the source reconnects to ask again.
    pub fn finished(chat: Chat, message: Message) -> laravel::Result<Self> {
        let mut replacement = None;
        if message.is_finished() {
            replacement = Some(Event::message(replace(&chat, &message).render()?));
        }

        Ok(Self(EventStream::new(laravel::stream::iter(replacement))))
    }
}

impl IntoResponse for ReplyStream {
    fn into_response(self) -> Response {
        self.0.without_end_event().into_response()
    }
}

fn message_id(message: &Message) -> String {
    turbo::dom_id("message", message.id)
}

fn replace(chat: &Chat, message: &Message) -> TurboStream {
    TurboStream::replace(message_id(message)).view("chats._message", data! { chat, message })
}

fn step(message: &Message, call: &ai::ToolCall, result: Option<&ai::ToolResult>) -> impl IntoViewData {
    let summary = result.and_then(|result| agents::summary(call, result));

    data! { id => step_id(message, call), call, result, summary }
}

/// Providers' call ids are opaque, so keep only what's safe in an HTML id.
fn step_id(message: &Message, call: &ai::ToolCall) -> String {
    let call: String = call.id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();

    format!("{}_step_{call}", message_id(message))
}
