use laravel::auth::{Access, policy};
use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Chat, User};

/// Where a channel's conversations happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Messenger,
    Instagram,
    Whatsapp,
}

impl Platform {
    /// The most text Meta accepts in one message on the platform.
    pub fn message_limit(self) -> usize {
        match self {
            Platform::Messenger => 2000,
            Platform::Instagram => 1000,
            Platform::Whatsapp => 4096,
        }
    }
}

/// A Facebook Page, Instagram account, or WhatsApp number a user connected. Its conversations
/// become the user's chats, and the assistant answers them on the platform.
#[model]
pub struct Channel {
    pub id: i64,
    pub user_id: i64,
    pub platform: Platform,
    /// Meta's ID for the Page, Instagram account, or WhatsApp phone number.
    pub external_id: String,
    /// The Page's name, the Instagram username, or the WhatsApp number as people see it.
    pub name: String,
    /// The token that sends its messages: the Page's for Messenger and Instagram, the user's for
    /// WhatsApp.
    #[serde(skip)]
    pub token: Encrypted<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub chats: HasMany<Chat>,
}

/// A channel is its owner's alone. Anyone else gets a 404, so they can't tell which channels exist.
pub struct ChannelPolicy;

#[policy]
impl ChannelPolicy {
    pub fn delete(user: &User, channel: &Channel) -> Access {
        if user.id == channel.user_id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[factory(Channel)]
pub struct ChannelFactory;

impl ChannelFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Channel> {
        create!(Channel {
            user: User::factory(),
            platform: Platform::Messenger,
            external_id: fake
                .unique()
                .number(100_000_000_000_000_i64..1_000_000_000_000_000)
                .to_string(),
            name: fake.company(),
            token: "page-token",
        })
    }
}
