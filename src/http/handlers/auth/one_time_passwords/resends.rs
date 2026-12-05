use laravel::prelude::*;

use crate::http::flash;
use crate::i18n::t;
use crate::services::one_time_passwords;

/// Sends the pending login another one-time password, once a minute has passed since the last.
pub async fn store(session: Session) -> laravel::Result<Redirect> {
    one_time_passwords::resend(&session).await?;

    Ok(redirect!(super::edit).with(flash::NOTICE, t!("auth.flash.one_time_password_sent")))
}
