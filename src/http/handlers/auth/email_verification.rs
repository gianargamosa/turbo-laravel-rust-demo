use laravel::auth::{EmailVerification, InvalidVerificationLink, MustVerifyEmail};
use laravel::prelude::*;
use laravel::url::InvalidSignature;

use crate::http::flash;
use crate::http::handlers::chats;
use crate::i18n::t;
use crate::models::User;

/// Asks the user to open the link sent to their email, or sends them on once it's verified.
#[laravel::auth::page(verification_notice)]
pub async fn create(user: Authenticated<User>) -> Response {
    if user.has_verified_email() {
        return Redirect::intended(chats::index, ()).into_response();
    }

    view("auth.verify_email", data! { email => &user.email }).into_response()
}

/// Sends another verification link.
pub async fn store(user: Authenticated<User>, verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if user.has_verified_email() {
        return Ok(Redirect::intended(chats::index, ()));
    }

    verification.send_link(&user).await?;

    Ok(redirect!(create).with(flash::NOTICE, t!("auth.flash.verification_link_sent")))
}

/// Verifies the email from the link sent to it. An expired or changed link goes back to the
/// notice, where the user can ask for a new one.
#[laravel::auth::page(verify_email)]
pub async fn show(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    match verification.verify().await {
        Ok(_) => Ok(Redirect::intended(chats::index, ()).with(flash::NOTICE, t!("auth.flash.email_verified"))),
        Err(error) if error.is::<InvalidSignature>() || error.is::<InvalidVerificationLink>() => {
            Ok(redirect!(create).with(flash::NOTICE, t!("auth.flash.verification_link_invalid")))
        }
        Err(error) => Err(error),
    }
}
