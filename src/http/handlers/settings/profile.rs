use laravel::auth::{Auth, EmailVerification};
use laravel::hash::Password;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::flash;
use crate::http::handlers::settings;
use crate::i18n::t;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProfile {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email, ignore = user))]
    email: String,
    password: Option<Password>,
}

/// Saves the name and email. A new email needs the current password, so someone at an unlocked
/// laptop can't move the account to an address they control, and must be verified again.
pub async fn update(
    auth: Auth<User>,
    verification: EmailVerification<User>,
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdateProfile>,
) -> laravel::Result<Redirect> {
    let email_changed = form.email != user.email;

    if email_changed {
        let confirmed = match &form.password {
            Some(password) => auth.check_password(password).await?,
            None => false,
        };
        if !confirmed {
            invalid!(password => "settings.errors.password_incorrect");
        }
    }

    let email_verified_at = if email_changed { None } else { user.email_verified_at };
    update!(user {
        name: &form.name,
        email: &form.email,
        email_verified_at
    })
    .await?;

    if email_changed {
        verification.send_link(&user).await?;
    }

    Ok(redirect!(settings::show).with(flash::NOTICE, t!("settings.profile.updated")))
}
