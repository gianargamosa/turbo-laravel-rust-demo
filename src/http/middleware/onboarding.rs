use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::http::handlers::onboarding::name;
use crate::models::User;

/// Sends a user who hasn't finished onboarding to its first step.
#[middleware]
pub async fn require_onboarding(request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(user) = request.user::<User>().await?
        && !user.is_onboarded()
    {
        return Ok(redirect!(name::edit).into_response());
    }

    Ok(next.run(request).await)
}
