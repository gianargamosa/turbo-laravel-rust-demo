use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::services::meta::Meta;

/// Turn away webhooks Meta didn't sign with the app's secret.
#[middleware]
pub async fn verify_meta_signature(meta: Inject<Meta>, mut request: Request, next: Next) -> laravel::Result<Response> {
    request.load_input().await?;
    let signature = request.header("x-hub-signature-256").unwrap_or_default();
    let payload = request.content().or_abort(400)?;
    laravel::abort_if(!meta.signed(payload.as_ref(), signature), 403)?;

    Ok(next.run(request).await)
}
