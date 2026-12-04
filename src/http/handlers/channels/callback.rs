use laravel::auth::social;
use laravel::prelude::*;

use crate::channels;
use crate::http::flash;
use crate::i18n::t;
use crate::models::User;
use crate::services::meta::Meta;

/// Connect the accounts the user picked on Facebook, when Facebook sends them back.
pub async fn show(Authenticated(user): Authenticated<User>, meta: Inject<Meta>) -> laravel::Result<Redirect> {
    let profile = match social::user("facebook").await {
        Ok(profile) => profile,
        Err(social::Error::Denied) => {
            return Ok(redirect!(super::index).with(flash::ALERT, t!("channels.flash.denied")));
        }
        Err(error) => return Err(error.into()),
    };

    let token = meta.long_lived_token(&profile.token.access).await?;
    let accounts = meta.connect_accounts(&token).await?;
    let channels = channels::link(&user, accounts).await?;

    let message = match channels.len() {
        0 => t!("channels.flash.none"),
        1 => t!("channels.flash.connected.one"),
        count => t!("channels.flash.connected.other", count = count),
    };

    Ok(redirect!(super::index).with(flash::NOTICE, message))
}
