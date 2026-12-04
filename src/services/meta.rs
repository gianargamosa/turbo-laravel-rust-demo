//! Meta's Graph API, which connects Facebook Pages, Instagram accounts, and WhatsApp numbers,
//! verifies the webhooks their messages arrive on, and sends the assistant's replies.

mod webhook;

use hmac::{Hmac, KeyInit, Mac};
use laravel::config::Section;
use laravel::container::singleton;
use laravel::http::client::{self, PendingRequest};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use sha2::Sha256;

use crate::models::{Channel, Platform};

pub use webhook::{Incoming, Webhook};

#[derive(Debug, Clone, Section)]
pub struct MetaConfig {
    /// The Meta app's ID, which Facebook login uses too.
    #[env("FACEBOOK_CLIENT_ID")]
    pub app_id: Option<String>,
    /// The Meta app's secret, which signs its webhooks.
    #[env("FACEBOOK_CLIENT_SECRET")]
    pub app_secret: Option<String>,
    /// Any secret phrase, also entered as the webhook's verify token in the Meta app's dashboard.
    #[env("META_VERIFY_TOKEN")]
    pub verify_token: Option<String>,
    #[env("META_GRAPH_VERSION", default = "v23.0")]
    pub version: String,
}

/// The permissions connecting asks for: to list and message from Pages, their Instagram accounts,
/// and the WhatsApp Business accounts the user picks.
pub const SCOPES: [&str; 8] = [
    "pages_show_list",
    "pages_messaging",
    "pages_manage_metadata",
    "instagram_basic",
    "instagram_manage_messages",
    "business_management",
    "whatsapp_business_management",
    "whatsapp_business_messaging",
];

pub struct Meta {
    app_id: String,
    app_secret: String,
    verify_token: String,
    graph: String,
}

/// A Page, Instagram account, or WhatsApp number the user may connect.
#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub platform: Platform,
    pub external_id: String,
    pub name: String,
    pub token: String,
}

#[singleton]
async fn meta(config: Section<MetaConfig>) -> laravel::Result<Meta> {
    Ok(Meta::new(&config))
}

impl Meta {
    pub fn new(config: &MetaConfig) -> Self {
        Self {
            app_id: config.app_id.clone().unwrap_or_default(),
            app_secret: config.app_secret.clone().unwrap_or_default(),
            verify_token: config.verify_token.clone().unwrap_or_default(),
            graph: format!("https://graph.facebook.com/{}", config.version),
        }
    }

    /// Whether the app has the keys to connect accounts and receive their messages.
    pub fn is_configured(&self) -> bool {
        !self.app_id.is_empty() && !self.app_secret.is_empty() && !self.verify_token.is_empty()
    }

    /// Whether `token` is the verify token, which Meta sends when the webhook is set up.
    pub fn verifies(&self, token: &str) -> bool {
        !self.verify_token.is_empty() && token == self.verify_token
    }

    /// Whether Meta signed `payload` with the app's secret, going by its `X-Hub-Signature-256` header.
    pub fn signed(&self, payload: &[u8], signature: &str) -> bool {
        if self.app_secret.is_empty() {
            return false;
        }
        let Some(signature) = signature.strip_prefix("sha256=").and_then(|hex| hex::decode(hex).ok()) else {
            return false;
        };

        let mut mac =
            Hmac::<Sha256>::new_from_slice(self.app_secret.as_bytes()).expect("HMAC takes keys of any length");
        mac.update(payload);
        mac.verify_slice(&signature).is_ok()
    }

    /// Trade the short-lived token from Facebook login for one that lasts about 60 days. Page tokens
    /// fetched with it don't expire.
    pub async fn long_lived_token(&self, token: &str) -> laravel::Result<String> {
        #[derive(Deserialize)]
        struct Exchanged {
            access_token: String,
        }

        let exchanged: Exchanged = self
            .fetch(client::get(self.url("/oauth/access_token")).query([
                ("grant_type", "fb_exchange_token"),
                ("client_id", &self.app_id),
                ("client_secret", &self.app_secret),
                ("fb_exchange_token", token),
            ]))
            .await?;

        Ok(exchanged.access_token)
    }

    /// Every Page, Instagram account, and WhatsApp number the user let the app use, each subscribed
    /// to the app's webhooks so its messages arrive.
    pub async fn connect_accounts(&self, user_token: &str) -> laravel::Result<Vec<Account>> {
        let mut accounts = Vec::new();

        for page in self.pages(user_token).await? {
            self.subscribe(&page.id, &page.access_token, Some("messages")).await?;
            accounts.extend(page.accounts());
        }

        for business in self.whatsapp_businesses(user_token).await? {
            self.subscribe(&business, user_token, None).await?;
            accounts.extend(self.whatsapp_numbers(&business, user_token).await?);
        }

        Ok(accounts)
    }

    /// Send `text` to `contact` on `channel`, in as many messages as the platform needs.
    pub async fn send(&self, channel: &Channel, contact: &str, text: &str) -> laravel::Result<()> {
        for part in split(text, channel.platform.message_limit()) {
            let request = match channel.platform {
                Platform::Messenger | Platform::Instagram => client::post(self.url("/me/messages")).json(json!({
                    "recipient": { "id": contact },
                    "messaging_type": "RESPONSE",
                    "message": { "text": part },
                })),
                Platform::Whatsapp => client::post(self.url("/{id}/messages"))
                    .url_parameters([("id", &channel.external_id)])
                    .json(json!({
                        "messaging_product": "whatsapp",
                        "to": contact,
                        "type": "text",
                        "text": { "body": part },
                    })),
            };

            request.token(&channel.token).ensure_successful().await?;
        }

        Ok(())
    }

    async fn pages(&self, user_token: &str) -> laravel::Result<Vec<Page>> {
        let pages: List<Page> = self
            .fetch(client::get(self.url("/me/accounts")).token(user_token).query([
                ("fields", "id,name,access_token,instagram_business_account{id,username}"),
                ("limit", "100"),
            ]))
            .await?;

        Ok(pages.data)
    }

    /// The WhatsApp Business accounts the user picked when they connected, which Meta lists as the
    /// targets of the token's WhatsApp permission.
    async fn whatsapp_businesses(&self, user_token: &str) -> laravel::Result<Vec<String>> {
        let debugged: Debugged = self
            .fetch(
                client::get(self.url("/debug_token"))
                    .token(format!("{}|{}", self.app_id, self.app_secret))
                    .query([("input_token", user_token)]),
            )
            .await?;

        Ok(debugged
            .data
            .granular_scopes
            .into_iter()
            .filter(|scope| scope.scope == "whatsapp_business_management")
            .flat_map(|scope| scope.target_ids)
            .collect())
    }

    async fn whatsapp_numbers(&self, business: &str, user_token: &str) -> laravel::Result<Vec<Account>> {
        let numbers: List<PhoneNumber> = self
            .fetch(
                client::get(self.url("/{id}/phone_numbers"))
                    .url_parameters([("id", business)])
                    .token(user_token)
                    .query([("fields", "id,display_phone_number,verified_name")]),
            )
            .await?;

        Ok(numbers
            .data
            .into_iter()
            .map(|number| number.account(user_token))
            .collect())
    }

    /// Subscribe the app to the webhooks of a Page or WhatsApp Business account.
    async fn subscribe(&self, id: &str, token: &str, fields: Option<&str>) -> laravel::Result<()> {
        let request = client::post(self.url("/{id}/subscribed_apps"))
            .url_parameters([("id", id)])
            .token(token);
        let request = match fields {
            Some(fields) => request.query([("subscribed_fields", fields)]),
            None => request,
        };

        request.ensure_successful().await?;

        Ok(())
    }

    async fn fetch<T: DeserializeOwned>(&self, request: PendingRequest) -> laravel::Result<T> {
        Ok(request.ensure_successful().await?.json()?)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.graph)
    }
}

#[derive(Deserialize)]
struct List<T> {
    data: Vec<T>,
}

#[derive(Deserialize)]
struct Page {
    id: String,
    name: String,
    access_token: String,
    instagram_business_account: Option<InstagramAccount>,
}

#[derive(Deserialize)]
struct InstagramAccount {
    id: String,
    username: Option<String>,
}

impl Page {
    /// The Page, and the Instagram account linked to it, which both send with the Page's token.
    fn accounts(self) -> Vec<Account> {
        let instagram = self.instagram_business_account.map(|instagram| Account {
            platform: Platform::Instagram,
            name: format!("@{}", instagram.username.as_deref().unwrap_or(&instagram.id)),
            external_id: instagram.id,
            token: self.access_token.clone(),
        });
        let page = Account {
            platform: Platform::Messenger,
            external_id: self.id,
            name: self.name,
            token: self.access_token,
        };

        [Some(page), instagram].into_iter().flatten().collect()
    }
}

#[derive(Deserialize)]
struct Debugged {
    data: TokenInfo,
}

#[derive(Deserialize)]
struct TokenInfo {
    #[serde(default)]
    granular_scopes: Vec<GranularScope>,
}

#[derive(Deserialize)]
struct GranularScope {
    scope: String,
    #[serde(default)]
    target_ids: Vec<String>,
}

#[derive(Deserialize)]
struct PhoneNumber {
    id: String,
    display_phone_number: Option<String>,
    verified_name: Option<String>,
}

impl PhoneNumber {
    fn account(self, token: &str) -> Account {
        let name = [self.verified_name, self.display_phone_number]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");

        Account {
            platform: Platform::Whatsapp,
            external_id: self.id,
            name,
            token: token.to_owned(),
        }
    }
}

/// Split `text` into parts of at most `limit` characters, between paragraphs or words where it can.
pub fn split(text: &str, limit: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text.trim();

    while rest.chars().count() > limit {
        let end = rest.char_indices().nth(limit).map_or(rest.len(), |(index, _)| index);
        let head = &rest[..end];
        let cut = head
            .rfind("\n\n")
            .or_else(|| head.rfind(char::is_whitespace))
            .filter(|&cut| cut > 0)
            .unwrap_or(end);

        parts.push(rest[..cut].trim_end().to_owned());
        rest = rest[cut..].trim_start();
    }

    if !rest.is_empty() {
        parts.push(rest.to_owned());
    }

    parts
}
