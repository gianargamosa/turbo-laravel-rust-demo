use ai::Provider;
use laravel::auth::{Access, policy};
use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model, update};
use laravel::prelude::OrAbort;
use laravel::time::Timestamp;

use crate::i18n::t;
use crate::models::{Attachment, KnowledgeSource, Message, Post, Role, SourceStatus, Status, User};

#[model]
pub struct Chat {
    pub id: i64,
    pub user_id: i64,
    /// The chat's first question, once it has one.
    pub title: Option<String>,
    /// The provider chosen in the chat's composer, for its replies.
    pub ai_provider: Option<String>,
    /// Whether the chat's replies may search the web.
    #[default]
    pub web: bool,
    /// The connected Page, Instagram account, or WhatsApp number the chat came in on, if any.
    pub channel_id: Option<i64>,
    /// Who the chat is with on the channel: their ID on Messenger or Instagram, or their WhatsApp number.
    pub contact_id: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub messages: HasMany<Message>,
}

impl Chat {
    /// Questions to start a chat with, about the newest knowledge sources the assistant can search
    /// and the newest posts, so each points at content that exists. None when there's no content.
    pub async fn starters() -> laravel::Result<Vec<String>> {
        let sources = KnowledgeSource::query()
            .filter(KnowledgeSource::status.eq(SourceStatus::Ready))
            .order_by(KnowledgeSource::id.desc())
            .limit(2)
            .get()
            .await?;
        let posts = Post::query().order_by(Post::id.desc()).limit(2).get().await?;

        let about_sources = sources
            .iter()
            .map(|source| t!("chats.starters.knowledge", title = source.title));
        let about_posts = posts.iter().map(|post| t!("chats.starters.post", title = post.title));

        Ok(about_sources.chain(about_posts).collect())
    }

    /// Answer the chat with `provider` from now on, searching the web when `web` is on, and
    /// start `user`'s new chats with that provider too.
    pub async fn choose(&mut self, user: &mut User, provider: Provider, web: bool) -> laravel::Result<()> {
        let name = Some(provider.as_str());

        if self.ai_provider.as_deref() != name || self.web != web {
            update!(self { ai_provider: name, web }).await?;
        }
        if user.ai_provider.as_deref() != name {
            update!(user { ai_provider: name }).await?;
        }

        Ok(())
    }

    /// The chat's messages, oldest first, with their attachments.
    pub async fn conversation(&self) -> laravel::Result<Vec<Message>> {
        self.messages()
            .with(Message::attachments)
            .order_by(Message::id.asc())
            .get()
            .await
    }

    /// Where a chat's attachments are kept on the default disk.
    pub fn directory(id: i64) -> String {
        format!("chats/{id}")
    }

    /// Add `question` and its files to the chat with the assistant's reply, pending until it's
    /// written. The chat's first question names it, or its first file when it has no text.
    pub async fn ask(&mut self, question: String, files: &[UploadedFile]) -> laravel::Result<(Message, Message)> {
        let question = create!(Message {
            chat: &*self,
            role: Role::User,
            content: question,
            status: Status::Done,
        })
        .await?;
        for file in files {
            Attachment::store(&question, file).await?;
        }
        let question = Message::query()
            .with(Message::attachments)
            .filter(Message::id.eq(question.id))
            .first()
            .await?
            .or_abort(404)?;
        let reply = create!(Message {
            chat: &*self,
            role: Role::Assistant,
            content: "",
            status: Status::Pending,
        })
        .await?;

        if self.title.is_none() {
            let first_file = files.first().map(|file| file.client_name().to_owned());
            let title = Some(question.content.clone())
                .filter(|text| !text.is_empty())
                .or(first_file);
            let chat = self;
            update!(chat { title }).await?;
        }

        Ok((question, reply))
    }
}

/// A chat is its owner's alone. Anyone else gets a 404, so they can't tell which chats exist.
pub struct ChatPolicy;

#[policy]
impl ChatPolicy {
    pub fn view(user: &User, chat: &Chat) -> Access {
        Self::owns(user, chat)
    }

    /// The assistant answers a channel's chats on the channel, so nobody writes in them here.
    pub fn update(user: &User, chat: &Chat) -> Access {
        if chat.channel_id.is_some() {
            return Access::deny(t!("channels.chat.read_only"));
        }

        Self::owns(user, chat)
    }

    pub fn delete(user: &User, chat: &Chat) -> Access {
        Self::owns(user, chat)
    }
}

impl ChatPolicy {
    fn owns(user: &User, chat: &Chat) -> Access {
        if user.id == chat.user_id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[factory(Chat)]
pub struct ChatFactory;

impl ChatFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Chat> {
        create!(Chat {
            user: User::factory(),
            title: Some(fake.sentence()),
        })
    }
}
