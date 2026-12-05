use laravel::prelude::*;
use laravel::view::View;

use crate::http::flash;
use crate::http::handlers::chats;
use crate::i18n::t;
use crate::models::{PrimaryRole, User};
use crate::services::onboarding::{self, RoleStep};

pub async fn edit(user: Authenticated<User>) -> View {
    view(
        "onboarding.role",
        data! { roles => PrimaryRole::ALL, role => user.primary_role },
    )
}

/// Saves the role, the last step, and lets the user into the app.
pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(step): Valid<RoleStep>,
) -> laravel::Result<Redirect> {
    onboarding::finish(&mut user, step).await?;

    Ok(Redirect::intended(chats::index, ()).with(flash::NOTICE, t!("onboarding.flash.done", name = user.name)))
}
