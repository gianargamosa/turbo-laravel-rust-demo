use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::invalid;
use turbo::{Selector, TurboStream};

use crate::http::forms;
use crate::i18n::t;
use crate::models::{Chat, ChatFile, ChatPolicy, User, file_type};
use crate::services::assistant::Assistant;

#[laravel::input]
#[validate(authorize(ChatPolicy::update, route("chat")))]
pub struct MessageForm {
    #[validate(required_without(files).message("chats.errors.message_required"), max_length(2000))]
    pub content: Option<String>,
    /// At most 5 MB each, the most Anthropic accepts for an image.
    #[serde(default)]
    #[validate(max_items(5), max_kilobytes(5120), ChatFile)]
    pub files: Vec<UploadedFile>,
    /// The provider picked in the composer; the chat's current one when missing.
    pub provider: Option<String>,
}

/// Ask a question with the provider picked in the composer, and add the assistant's reply to the
/// page, empty until it streams in.
pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    assistant: Inject<Assistant>,
    mut chat: Chat,
    request: Request,
) -> laravel::Result<Response> {
    let form: MessageForm = forms::validate(&request, async || {
        Ok(view(
            "chats.show",
            data! {
                messages => chat.conversation().await?,
                providers => assistant.options(),
                provider => assistant.provider_for(&chat, &user),
                chat => &chat,
            },
        ))
    })
    .await?;
    let provider = match form.provider.as_deref() {
        None => assistant.provider_for(&chat, &user),
        Some(name) => match assistant.available(name) {
            Some(option) => option.provider,
            None => invalid!(provider => t!("chats.errors.provider_unavailable")),
        },
    };
    let documents = form
        .files
        .iter()
        .any(|file| !file_type(file).is_some_and(|mime| mime.starts_with("image/")));

    if documents && !provider.reads_documents() {
        invalid!(files => t!("chats.errors.documents_unsupported"));
    }

    chat.choose(&mut user, provider).await?;

    let naming = chat.title.is_none();
    let (question, reply) = chat.ask(form.content.unwrap_or_default(), &form.files).await?;

    if !turbo::wants_stream(&request) {
        return Ok(redirect!(super::show, &chat).into_response());
    }

    let mut streams = turbo::streams([
        TurboStream::append("messages").view("chats._message", data! { chat => &chat, message => question }),
        TurboStream::append("messages").view("chats._message", data! { chat => &chat, message => reply }),
        TurboStream::replace("new_message").view(
            "chats._form",
            data! { providers => assistant.options(), provider, chat => &chat },
        ),
    ]);

    if naming {
        let titles = Selector::new(format!("#chat_title, #{}_title", turbo::dom_id("chat", chat.id)));
        streams.extend([TurboStream::update(titles).view("chats._text", data! { text => &chat.title })]);
    }

    Ok(streams.into_response())
}
