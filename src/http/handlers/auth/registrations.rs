use laravel::auth::{Auth, EmailVerification};
use laravel::hash::Password;
use laravel::model::create;
use laravel::prelude::*;
use laravel::view::View;

use crate::http::flash;
use crate::http::handlers::auth::email_verification;
use crate::i18n::t;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Registration {
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn create() -> View {
    view("auth.register", ())
}

/// Creates the account, signs the user in, and sends a link to verify their email. The user's name
/// comes later, in onboarding.
pub async fn store(
    auth: Auth<User>,
    verification: EmailVerification<User>,
    Valid(form): Valid<Registration>,
) -> laravel::Result<Redirect> {
    let user = create!(User {
        name: "",
        email: &form.email,
        password: &form.password,
    })
    .await?;

    auth.login(&user).await?;
    verification.send_link(&user).await?;

    Ok(redirect!(email_verification::create).with(flash::NOTICE, t!("auth.flash.registered")))
}
