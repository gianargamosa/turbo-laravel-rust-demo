use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken};
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Channel, Chat};

/// What the user mostly does, which they tell us when they start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PrimaryRole {
    Support,
    Success,
    Sales,
    Marketing,
    Operations,
    Engineering,
    Founder,
    Other,
}

impl PrimaryRole {
    pub const ALL: [Self; 8] = [
        Self::Support,
        Self::Success,
        Self::Sales,
        Self::Marketing,
        Self::Operations,
        Self::Engineering,
        Self::Founder,
        Self::Other,
    ];
}

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    /// The AI provider the user chose to answer their chats, such as `openai`. `None` uses the app's default.
    /// The provider last chosen in a chat, which new chats start with.
    pub ai_provider: Option<String>,
    pub primary_role: Option<PrimaryRole>,
    /// When the user finished onboarding; until then, the app sends them to it.
    pub onboarded_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub chats: HasMany<Chat>,
    #[has_many]
    pub channels: HasMany<Channel>,
}

impl User {
    pub fn is_onboarded(&self) -> bool {
        self.onboarded_at.is_some()
    }
}

/// Mail goes to the user by name once they've given one in onboarding.
impl From<&User> for Address {
    fn from(user: &User) -> Self {
        match user.name.is_empty() {
            true => Address::new(&user.email),
            false => Address::new(&user.email).with_name(&user.name),
        }
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
            primary_role: Some(PrimaryRole::Support),
            onboarded_at: laravel::now(),
        })
    }

    pub fn not_onboarded(self) -> Self {
        self.state(|user, _| user.primary_role(None::<PrimaryRole>).onboarded_at(None::<Timestamp>))
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}
