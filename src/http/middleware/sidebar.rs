use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::{Chat, KnowledgeSource, User};

/// Share what the app shell's sidebar shows with every page: the signed-in user, their chats, and
/// how many knowledge sources there are.
#[middleware]
pub async fn share_sidebar(request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(user) = request.user::<User>().await? {
        let chats = user.chats().order_by(Chat::id.desc()).get().await?;
        let knowledge_count = KnowledgeSource::query().count().await?;

        laravel::view::share("chats", chats);
        laravel::view::share("knowledge_count", knowledge_count);
        laravel::view::share("user", user);
    }

    Ok(next.run(request).await)
}
