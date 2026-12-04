use laravel::prelude::*;
use serde::Deserialize;

use crate::channels;
use crate::services::meta::{Meta, Webhook};

/// The challenge Meta sends when the webhook is set up in the Meta app's dashboard. Its keys have
/// dots, such as `hub.mode`, which `Query` reads as nested fields, so it's decoded by hand...
#[derive(Deserialize)]
pub struct Challenge {
    #[serde(rename = "hub.mode")]
    pub mode: String,
    #[serde(rename = "hub.verify_token")]
    pub verify_token: String,
    #[serde(rename = "hub.challenge")]
    pub challenge: String,
}

/// Answer Meta's challenge, when it comes with the app's verify token.
pub async fn show(meta: Inject<Meta>, request: Request) -> laravel::Result<String> {
    let hub: Challenge =
        serde_urlencoded::from_str(request.uri().query().unwrap_or_default()).map_err(|_| laravel::abort(400))?;
    laravel::abort_if(hub.mode != "subscribe" || !meta.verifies(&hub.verify_token), 403)?;

    Ok(hub.challenge)
}

/// Take in the messages in a webhook. Meta sends a webhook again until it gets a `200`, so they're
/// answered from the queue rather than before responding.
pub async fn store(request: Request) -> laravel::Result<&'static str> {
    let payload = request.content().or_abort(400)?;
    let webhook: Webhook = serde_json::from_slice(payload).map_err(|_| laravel::abort(400))?;

    for incoming in webhook.messages() {
        channels::receive(incoming).await?;
    }

    Ok("EVENT_RECEIVED")
}
