pub mod resends;

use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use laravel::view::View;

use crate::http::flash;
use crate::http::handlers::chats;
use crate::i18n::t;
use crate::models::User;
use crate::services::one_time_passwords::{self, PendingLogin};

#[laravel::input]
#[validate(anyone)]
pub struct OneTimePasswordRequest {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct OneTimePasswordLogin {
    #[validate(required, digits(6))]
    one_time_password: String,
    #[serde(default)]
    remember: bool,
}

pub async fn create() -> View {
    view("auth.one_time_password", ())
}

/// Emails a one-time password, with the same notice whether or not the email has an account.
pub async fn store(session: Session, Valid(form): Valid<OneTimePasswordRequest>) -> laravel::Result<Redirect> {
    one_time_passwords::send(&session, &form.email).await?;

    Ok(redirect!(edit).with(flash::NOTICE, t!("auth.flash.one_time_password_sent")))
}

/// Asks for the one-time password, once there's an email it was sent to.
pub async fn edit(session: Session) -> Response {
    match PendingLogin::current(&session) {
        Some(pending) => view(
            "auth.enter_one_time_password",
            data! { resend_in => pending.resend_in() },
        )
        .into_response(),
        None => redirect!(create).into_response(),
    }
}

pub async fn update(
    auth: Auth<User>,
    session: Session,
    Valid(form): Valid<OneTimePasswordLogin>,
) -> laravel::Result<Redirect> {
    let Some(user) = one_time_passwords::redeem(&session, &form.one_time_password).await? else {
        return Err(InvalidInput::new()
            .with("one_time_password", "auth.errors.one_time_password")
            .into());
    };

    auth.login(&user).remember(form.remember).await?;

    Ok(Redirect::intended(chats::index, ()).with(flash::NOTICE, t!("auth.flash.welcome_back", name = user.name)))
}
