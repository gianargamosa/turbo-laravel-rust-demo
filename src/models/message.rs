use laravel::db::{Json, values};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Attachment, Chat};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

/// Where an assistant's reply is: waiting for the page to ask for it, being written, or finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    Streaming,
    Done,
    Failed,
}

/// A web page a reply cites.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Citation {
    pub url: String,
    pub title: Option<String>,
}

impl From<ai::Citation> for Citation {
    fn from(citation: ai::Citation) -> Self {
        Self {
            url: citation.url,
            title: citation.title,
        }
    }
}

#[model]
pub struct Message {
    pub id: i64,
    pub chat_id: i64,
    pub role: Role,
    pub content: String,
    pub status: Status,
    /// Meta's ID for a message that came in on a channel, so a webhook Meta sends again is ignored.
    pub external_id: Option<String>,
    /// The web pages a reply drew on, when the chat searched the web.
    #[default]
    pub citations: Json<Vec<Citation>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub chat: BelongsTo<Chat>,
    #[has_many]
    pub attachments: HasMany<Attachment>,
}

impl Message {
    pub fn is_finished(&self) -> bool {
        matches!(self.status, Status::Done | Status::Failed)
    }

    /// Move a pending reply to `streaming`, saying whether this call was the one that did, so only
    /// one writer ever works on a reply.
    pub async fn claim(&self) -> laravel::Result<bool> {
        let claimed = Message::query()
            .filter(Message::id.eq(self.id))
            .filter(Message::status.eq(Status::Pending))
            .update_values(values! { status: Status::Streaming })
            .await?;

        Ok(claimed == 1)
    }
}

impl From<&Message> for ai::Message {
    fn from(message: &Message) -> Self {
        let attachments = message
            .attachments
            .try_loaded()
            .into_iter()
            .flatten()
            .map(Attachment::to_ai);

        match message.role {
            Role::User => ai::Message::user(&message.content).with_attachments(attachments),
            Role::Assistant => ai::Message::assistant(&message.content),
        }
    }
}

#[factory(Message)]
pub struct MessageFactory;

impl MessageFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Message> {
        create!(Message {
            chat: Chat::factory(),
            role: Role::User,
            content: fake.sentence(),
            status: Status::Done,
        })
    }
}
