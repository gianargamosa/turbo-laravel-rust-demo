use laravel::prelude::*;
use laravel::routing::{Action, resource};

use crate::http::handlers::webhooks::meta;
use crate::http::middleware::verify_meta_signature;

/// Webhooks other services call, outside the `web` and `api` groups: no session, no CSRF check,
/// and each verified its own way.
pub fn routes(route: &mut Router) {
    route.prefix("/webhooks").group(|route| {
        resource!(meta::{show, store})
            .single()
            .middleware_for([Action::Store], verify_meta_signature);
    });
}
