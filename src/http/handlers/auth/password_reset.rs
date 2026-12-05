use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::view::View;

use crate::http::flash;
use crate::http::handlers::auth::sessions;
use crate::i18n::t;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPassword {
    #[validate(required)]
    token: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

#[laravel::query]
pub struct ResetLink {
    #[default]
    email: String,
}

pub async fn create() -> View {
    view("auth.forgot_password", ())
}

/// Sends a reset link, with the same notice whether or not the email has an account.
pub async fn store(passwords: Passwords<User>, Valid(form): Valid<ForgotPassword>) -> laravel::Result<Redirect> {
    passwords.send_reset_link(&form.email).await?;

    Ok(redirect!(create).with(flash::NOTICE, t!("auth.flash.reset_link_sent")))
}

#[laravel::auth::page(reset_password)]
pub async fn edit(Params(token): Params<String>, Query(ResetLink { email }): Query<ResetLink>) -> View {
    view("auth.reset_password", data! { token => token, email => email })
}

pub async fn update(passwords: Passwords<User>, Valid(form): Valid<ResetPassword>) -> laravel::Result<Redirect> {
    passwords.reset(&form.email, &form.token, &form.password).await?;

    Ok(redirect!(sessions::create).with(flash::NOTICE, t!("auth.flash.password_reset")))
}
