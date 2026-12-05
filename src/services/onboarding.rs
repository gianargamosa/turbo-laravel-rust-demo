//! Getting to know a new user, one step at a time: their name, then their primary role.

use laravel::model::update;

use crate::models::{PrimaryRole, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NameStep {
    #[validate(required, max_length(255))]
    pub name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RoleStep {
    #[validate(
        required.message("onboarding.errors.role_required"),
        one_of("support", "success", "sales", "marketing", "operations", "engineering", "founder", "other")
    )]
    pub role: PrimaryRole,
}

pub async fn save_name(user: &mut User, step: NameStep) -> laravel::Result<()> {
    update!(user { name: step.name.trim() }).await
}

/// Save the user's primary role, the last step, which lets them into the app.
pub async fn finish(user: &mut User, step: RoleStep) -> laravel::Result<()> {
    update!(user {
        primary_role: Some(step.role),
        onboarded_at: laravel::now()
    })
    .await
}
