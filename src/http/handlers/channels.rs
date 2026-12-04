pub mod callback;

use laravel::auth::social;
use laravel::prelude::*;
use laravel::view::View;

use crate::http::flash;
use crate::i18n::t;
use crate::models::{Channel, ChannelPolicy, User};
use crate::services::meta::{Meta, SCOPES};

pub async fn index(user: Authenticated<User>, meta: Inject<Meta>) -> laravel::Result<View> {
    let channels = user.channels().order_by(Channel::id.asc()).get().await?;

    Ok(view(
        "channels.index",
        data! {
            channels,
            configured => meta.is_configured(),
            webhook_url => route!(super::webhooks::meta::store)?,
            callback_url => route!(callback::show)?,
            section => "channels",
        },
    ))
}

/// Send the user to Facebook to pick the Pages, Instagram accounts, and WhatsApp numbers to connect.
pub async fn create(meta: Inject<Meta>) -> laravel::Result<Redirect> {
    if !meta.is_configured() {
        return Ok(redirect!(index).with(flash::ALERT, t!("channels.flash.not_configured")));
    }

    social::provider("facebook").scopes(SCOPES).redirect()
}

/// Disconnect a channel, and delete its conversations.
pub async fn destroy(user: Authenticated<User>, channel: Channel) -> laravel::Result<Redirect> {
    user.authorize(ChannelPolicy::delete, &channel).await?;

    let name = channel.name.clone();
    channel.delete().await?;

    Ok(redirect!(index).with(flash::NOTICE, t!("channels.flash.disconnected", name = name)))
}
