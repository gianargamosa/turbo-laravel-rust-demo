use laravel::http::NoContent;
use laravel::prelude::*;

use crate::models::{Chat, User};
use crate::services::assistant::Assistant;
use crate::services::chats::{self, ModelChoice};

/// Keep the model picked in the composer, as soon as it's picked.
pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    assistant: Inject<Assistant>,
    mut chat: Chat,
    Valid(choice): Valid<ModelChoice>,
) -> laravel::Result<NoContent> {
    chats::choose_model(&assistant, &mut user, &mut chat, choice).await?;

    Ok(NoContent)
}
