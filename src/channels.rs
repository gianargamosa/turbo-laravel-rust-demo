//! Conversations on connected Facebook Pages, Instagram accounts, and WhatsApp numbers. Each person
//! who writes in gets a chat with the channel's owner, and the assistant answers them there.

use std::pin::pin;

use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use laravel::stream::TryStreamExt;

use crate::models::{Channel, Chat, Message, Status, User};
use crate::services::assistant::{Assistant, Progress};
use crate::services::meta::{Account, Incoming, Meta};

/// Save the accounts `user` connected, taking over any that were connected before, by them or
/// anyone else, since Meta only lets one token message from each.
pub async fn link(user: &User, accounts: Vec<Account>) -> laravel::Result<Vec<Channel>> {
    let mut channels = Vec::with_capacity(accounts.len());

    for account in accounts {
        let channel = Channel::update_or_create(
            Channel::platform.eq(account.platform) & Channel::external_id.eq(&account.external_id),
            create!(Channel {
                user,
                name: account.name,
                token: account.token,
                ..
            }),
        )
        .await?;
        channels.push(channel);
    }

    Ok(channels)
}

/// Add a message someone sent to a connected channel to their chat, and queue the assistant's
/// answer. Messages Meta sends again, and messages to channels nobody connected, are ignored.
pub async fn receive(incoming: Incoming) -> laravel::Result<()> {
    let Some(channel) =
        Channel::first_where(Channel::platform.eq(incoming.platform) & Channel::external_id.eq(&incoming.account_id))
            .await?
    else {
        return Ok(());
    };

    if Message::query()
        .filter(Message::external_id.eq(&incoming.message_id))
        .exists()
        .await?
    {
        return Ok(());
    }

    let mut chat = Chat::first_or_create(
        Chat::channel_id.eq(channel.id) & Chat::contact_id.eq(&incoming.contact_id),
        create!(Chat {
            user_id: channel.user_id,
            ..
        }),
    )
    .await?;
    let (mut question, reply) = chat.ask(incoming.text, &[]).await?;
    update!(question {
        external_id: Some(incoming.message_id)
    })
    .await?;

    AnswerOnChannel { chat, reply }.dispatch().await?;

    Ok(())
}

/// Write the assistant's reply in a channel's chat, and send it to the person on the platform.
///
/// When sending fails, the job is tried again, and sends the reply it already wrote.
#[derive(Queueable)]
pub struct AnswerOnChannel {
    pub chat: Chat,
    pub reply: Message,
}

#[job(name = "channels.answer", timeout = 5.minutes())]
impl AnswerOnChannel {
    async fn handle(self, assistant: Inject<Assistant>, meta: Inject<Meta>) -> laravel::Result<()> {
        let (Some(channel_id), Some(contact)) = (self.chat.channel_id, self.chat.contact_id.clone()) else {
            return Ok(());
        };
        let Some(channel) = Channel::find(channel_id).await? else {
            return Ok(());
        };

        let reply = match self.reply.claim().await? {
            true => write(&assistant, self.chat, self.reply).await?,
            false => Message::find(self.reply.id).await?,
        };

        match reply.filter(|reply| reply.status == Status::Done) {
            Some(reply) => meta.send(&channel, &contact, &reply.content).await,
            None => Ok(()),
        }
    }
}

async fn write(assistant: &Assistant, chat: Chat, reply: Message) -> laravel::Result<Option<Message>> {
    let owner = User::find(chat.user_id).await?.or_abort(404)?;
    let mut progress = pin!(assistant.write(&owner, chat, reply));

    while let Some(step) = progress.try_next().await? {
        if let Progress::Finished(reply) = step {
            return Ok(Some(reply));
        }
    }

    Ok(None)
}
