//! Facebook login, which connects people's Pages, Instagram accounts, and WhatsApp numbers.

use laravel::auth::social::{self, Driver, Profile, Tokens};
use laravel::http::client;
use serde_json::Value;

use crate::services::meta::MetaConfig;

pub struct Facebook {
    version: String,
}

impl Facebook {
    pub fn new(config: &MetaConfig) -> Self {
        Self {
            version: config.version.clone(),
        }
    }
}

impl Driver for Facebook {
    fn authorize_url(&self) -> String {
        format!("https://www.facebook.com/{}/dialog/oauth", self.version)
    }

    fn token_url(&self) -> String {
        format!("https://graph.facebook.com/{}/oauth/access_token", self.version)
    }

    fn scopes(&self) -> &[&str] {
        &["public_profile"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        let user: Value = client::get(format!("https://graph.facebook.com/{}/me", self.version))
            .query([("fields", "id,name")])
            .token(tokens.access_token())
            .ensure_successful()
            .await
            .and_then(|response| response.json())
            .map_err(|error| social::Error::Provider(error.to_string()))?;

        Ok(Profile {
            id: user["id"].as_str().unwrap_or_default().to_owned(),
            name: user["name"].as_str().map(str::to_owned),
            nickname: None,
            email: None,
            avatar: None,
            raw: user,
        })
    }
}
