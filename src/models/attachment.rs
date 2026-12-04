use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, create, model};
use laravel::time::Timestamp;
use laravel::validation::{Field, InputValue, RuleError, ValidationRule};

use crate::i18n::t;
use crate::models::{Chat, Message};

/// A file sent with a message, kept on the default disk under its chat's directory.
#[model]
pub struct Attachment {
    pub id: i64,
    pub message_id: i64,
    pub name: String,
    pub path: String,
    pub mime_type: String,
    pub size: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub message: BelongsTo<Message>,
}

impl Attachment {
    /// Store `file` with `message`, in its chat's directory.
    pub async fn store(message: &Message, file: &UploadedFile) -> laravel::Result<Self> {
        let mime_type = file_type(file).unwrap_or("application/octet-stream");
        let path = file.store(Chat::directory(message.chat_id)).await?;

        create!(Attachment {
            message,
            name: file.client_name(),
            path,
            mime_type,
            size: file.size() as i64,
        })
        .await
    }

    pub fn is_image(&self) -> bool {
        self.mime_type.starts_with("image/")
    }

    /// The file as the AI SDK sends it, read from the disk when the prompt goes out.
    pub fn to_ai(&self) -> ai::Attachment {
        let attachment = match self.is_image() {
            true => ai::Image::from_storage(&self.path),
            false => ai::Document::from_storage(&self.path),
        };

        attachment.named(&self.name).with_mime_type(&self.mime_type)
    }
}

/// What a chat accepts: images and PDFs, known by their contents, and text files, which have no
/// signature, by their extension.
pub fn file_type(file: &UploadedFile) -> Option<&'static str> {
    const SNIFFED: [&str; 5] = ["image/jpeg", "image/png", "image/gif", "image/webp", "application/pdf"];

    if let Some(sniffed) = file.content_type() {
        return SNIFFED.into_iter().find(|accepted| *accepted == sniffed);
    }

    match file.client_extension()?.to_ascii_lowercase().as_str() {
        "txt" => Some("text/plain"),
        "md" | "markdown" => Some("text/markdown"),
        "csv" => Some("text/csv"),
        _ => None,
    }
}

/// Accepts files a chat can send: see [`file_type`].
pub struct ChatFile;

impl ValidationRule for ChatFile {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        let accepted = |value: &InputValue| value.as_file().and_then(file_type).is_some();
        let valid = match field.value {
            Some(InputValue::Array(files)) => files.iter().all(accepted),
            Some(value) => accepted(value),
            None => true,
        };

        match valid {
            true => Ok(()),
            false => Err(field.reject(t!("chats.errors.file_type"))),
        }
    }
}
