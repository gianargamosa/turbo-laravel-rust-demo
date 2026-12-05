use laravel::prelude::*;
use laravel::view::View;

use crate::http::handlers::onboarding::role;
use crate::models::User;
use crate::services::onboarding::{self, NameStep};

pub async fn edit(user: Authenticated<User>) -> View {
    view("onboarding.name", data! { full_name => &user.name })
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(step): Valid<NameStep>,
) -> laravel::Result<Redirect> {
    onboarding::save_name(&mut user, step).await?;

    Ok(redirect!(role::edit))
}
