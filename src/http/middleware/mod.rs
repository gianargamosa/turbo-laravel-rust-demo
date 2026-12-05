mod onboarding;
mod sidebar;
mod webhooks;

pub use onboarding::require_onboarding;
pub use sidebar::share_sidebar;
pub use webhooks::verify_meta_signature;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}
