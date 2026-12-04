use laravel::prelude::*;
use laravel::storage::{self, FileResponse};

use crate::models::{Attachment, ChatPolicy, User};

/// Show a file from a chat, to its owner only.
pub async fn show(user: Authenticated<User>, attachment: Attachment) -> laravel::Result<FileResponse> {
    let message = attachment.message().first().await?.or_abort(404)?;
    let chat = message.chat().first().await?.or_abort(404)?;

    user.authorize(ChatPolicy::view, &chat).await?;

    Ok(storage::response(&attachment.path)?
        .content_type(&attachment.mime_type)
        .name(&attachment.name))
}
