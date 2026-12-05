//! Starting chats, asking questions in them with the model picked in the composer, and removing
//! them.

use ai::Provider;
use laravel::http::UploadedFile;
use laravel::model::create;
use laravel::storage;
use laravel::validation::invalid;

use crate::i18n::t;
use crate::models::{Chat, ChatFile, ChatPolicy, Message, User, file_type};
use crate::services::assistant::Assistant;
use crate::services::web::WebSearch;

#[laravel::input]
#[validate(authorize(ChatPolicy::update, route("chat")))]
pub struct NewMessage {
    #[validate(required_without(files).message("chats.errors.message_required"), max_length(2000))]
    pub content: Option<String>,
    /// At most 5 MB each, the most Anthropic accepts for an image.
    #[serde(default)]
    #[validate(max_items(5), max_kilobytes(5120), ChatFile)]
    pub files: Vec<UploadedFile>,
    /// The provider picked in the composer; the chat's current one when missing.
    pub provider: Option<String>,
    #[serde(default)]
    pub web: bool,
}

/// A question asked in a chat, with the reply that answers it once it's written.
pub struct Asked {
    pub question: Message,
    pub reply: Message,
    pub provider: Provider,
    /// Whether the question gave the chat its title.
    pub named: bool,
}

/// Ask `message` in `chat` with the provider and web search picked in the composer, which the chat
/// keeps for its next questions. The reply is pending until the page asks for it.
pub async fn ask(
    assistant: &Assistant,
    user: &mut User,
    chat: &mut Chat,
    message: NewMessage,
) -> laravel::Result<Asked> {
    let provider = match message.provider.as_deref() {
        None => assistant.provider_for(chat, user),
        Some(name) => match assistant.available(name) {
            Some(option) => option.provider,
            None => invalid!(provider => t!("chats.errors.provider_unavailable")),
        },
    };

    if has_documents(&message.files) && !provider.reads_documents() {
        invalid!(files => t!("chats.errors.documents_unsupported"));
    }

    let web = WebSearch::choose(provider, message.web)?;
    chat.choose(user, provider, web).await?;

    let named = chat.title.is_none();
    let (question, reply) = chat.ask(message.content.unwrap_or_default(), &message.files).await?;

    Ok(Asked {
        question,
        reply,
        provider,
        named,
    })
}

#[laravel::input]
#[validate(authorize(ChatPolicy::update, route("chat")))]
pub struct ModelChoice {
    #[validate(required)]
    pub provider: String,
}

/// Switch `chat` to the provider picked in the composer before anything is asked, so the pick
/// survives leaving the page. Web search stays on only if the new provider can search.
pub async fn choose_model(
    assistant: &Assistant,
    user: &mut User,
    chat: &mut Chat,
    choice: ModelChoice,
) -> laravel::Result<()> {
    let Some(option) = assistant.available(&choice.provider) else {
        invalid!(provider => t!("chats.errors.provider_unavailable"));
    };
    let provider = option.provider;
    let web = chat.web && WebSearch::supports(provider);

    chat.choose(user, provider, web).await
}

/// Start a new, empty chat for `user`.
pub async fn start(user: &User) -> laravel::Result<Chat> {
    create!(Chat {
        user,
        title: None::<String>,
    })
    .await
}

/// The chat `user` was last in, or a new one when they have none.
pub async fn latest_or_start(user: &User) -> laravel::Result<Chat> {
    match user.chats().order_by(Chat::id.desc()).first().await? {
        Some(chat) => Ok(chat),
        None => start(user).await,
    }
}

/// Delete a chat with its messages and their attachments.
pub async fn remove(chat: Chat) -> laravel::Result<()> {
    let directory = Chat::directory(chat.id);
    chat.delete().await?;

    storage::default_disk()?.delete_directory(&directory).await
}

/// Whether any of `files` is a document rather than an image.
fn has_documents(files: &[UploadedFile]) -> bool {
    files
        .iter()
        .any(|file| !file_type(file).is_some_and(|mime| mime.starts_with("image/")))
}
