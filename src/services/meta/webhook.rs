//! The payload Meta posts to the webhook: messages to Pages and Instagram accounts arrive as
//! `messaging` events, and messages to WhatsApp numbers as `messages` changes.

use serde::Deserialize;

use crate::models::Platform;

/// A message someone sent to a connected account.
#[derive(Debug, Clone, PartialEq)]
pub struct Incoming {
    pub platform: Platform,
    /// The Page, Instagram account, or WhatsApp phone number ID it was sent to.
    pub account_id: String,
    /// Who sent it: their ID on Messenger or Instagram, or their WhatsApp number.
    pub contact_id: String,
    pub message_id: String,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub struct Webhook {
    object: String,
    #[serde(default)]
    entry: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    id: String,
    #[serde(default)]
    messaging: Vec<Event>,
    #[serde(default)]
    changes: Vec<Change>,
}

#[derive(Debug, Deserialize)]
struct Event {
    sender: Sender,
    message: Option<EventMessage>,
}

#[derive(Debug, Deserialize)]
struct Sender {
    id: String,
}

#[derive(Debug, Deserialize)]
struct EventMessage {
    mid: String,
    text: Option<String>,
    #[serde(default)]
    is_echo: bool,
}

#[derive(Debug, Deserialize)]
struct Change {
    field: String,
    value: ChangeValue,
}

#[derive(Debug, Deserialize)]
struct ChangeValue {
    metadata: Option<Metadata>,
    #[serde(default)]
    messages: Vec<WhatsappMessage>,
}

#[derive(Debug, Deserialize)]
struct Metadata {
    phone_number_id: String,
}

#[derive(Debug, Deserialize)]
struct WhatsappMessage {
    from: String,
    id: String,
    text: Option<WhatsappText>,
}

#[derive(Debug, Deserialize)]
struct WhatsappText {
    body: String,
}

impl Webhook {
    /// The text messages in the webhook. Echoes of the account's own messages, and messages with no
    /// text, such as stickers, are left out.
    pub fn messages(self) -> Vec<Incoming> {
        let platform = match self.object.as_str() {
            "page" => Platform::Messenger,
            "instagram" => Platform::Instagram,
            "whatsapp_business_account" => Platform::Whatsapp,
            _ => return Vec::new(),
        };

        self.entry
            .into_iter()
            .flat_map(|entry| match platform {
                Platform::Whatsapp => entry.whatsapp_messages(),
                _ => entry.events(platform),
            })
            .filter(|incoming| !incoming.text.trim().is_empty())
            .collect()
    }
}

impl Entry {
    fn events(self, platform: Platform) -> Vec<Incoming> {
        let account_id = self.id;

        self.messaging
            .into_iter()
            .filter_map(|event| {
                let message = event.message.filter(|message| !message.is_echo)?;

                Some(Incoming {
                    platform,
                    account_id: account_id.clone(),
                    contact_id: event.sender.id,
                    message_id: message.mid,
                    text: message.text?,
                })
            })
            .collect()
    }

    fn whatsapp_messages(self) -> Vec<Incoming> {
        self.changes
            .into_iter()
            .filter(|change| change.field == "messages")
            .filter_map(|change| Some((change.value.metadata?.phone_number_id, change.value.messages)))
            .flat_map(|(account_id, messages)| {
                messages.into_iter().filter_map(move |message| {
                    Some(Incoming {
                        platform: Platform::Whatsapp,
                        account_id: account_id.clone(),
                        contact_id: message.from,
                        message_id: message.id,
                        text: message.text?.body,
                    })
                })
            })
            .collect()
    }
}
