use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{InvalidInput, ValidRequest};
use laravel::view::View;

use crate::http::flash;
use crate::http::handlers::chats;
use crate::i18n::t;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

/// The email error for a wrong email or password, which the login page shows as an alert.
const FAILED: &str = "auth.errors.failed";

#[laravel::auth::page(login)]
pub async fn create() -> View {
    view("auth.login", ())
}

/// Log in, allowing five failed attempts a minute for each email address and IP address.
pub async fn store(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{}", login.email, login.request().ip());

    rate_limit::check(&key, limit).await??;

    let Some(user) = auth.validate(&login.email, &login.password).await? else {
        rate_limit::hit(&key, limit).await?;
        return Err(InvalidInput::new().with("email", FAILED).into());
    };

    auth.login(&user).remember(login.remember).await?;
    rate_limit::clear(&key).await?;

    Ok(Redirect::intended(chats::index, ()).with(flash::NOTICE, t!("auth.flash.welcome_back", name = user.name)))
}

pub async fn destroy(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(redirect!(create).with(flash::NOTICE, t!("auth.flash.signed_out")))
}
