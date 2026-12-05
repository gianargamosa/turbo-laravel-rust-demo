//! Searching the web in chats that turn it on. The provider runs the search, so only providers
//! with a web search tool can.

use ai::Provider;
use laravel::config::Section;
use laravel::container::singleton;
use laravel::validation::invalid;

use crate::i18n::t;

#[derive(Debug, Clone, Section)]
pub struct WebSearchConfig {
    /// The most searches one reply may make. Anthropic only.
    #[env("WEB_SEARCH_MAX", default = 5)]
    pub max: u32,
    /// Search only these domains, such as `docs.example.com`. Anthropic and OpenAI.
    #[env("WEB_SEARCH_DOMAINS", separator = ",")]
    pub domains: Vec<String>,
}

/// The web search tool replies are written with, as the app configures it.
#[derive(Debug, Clone)]
pub struct WebSearch {
    max: u32,
    domains: Vec<String>,
}

#[singleton]
async fn web(config: Section<WebSearchConfig>) -> laravel::Result<WebSearch> {
    Ok(WebSearch {
        max: config.max,
        domains: config
            .domains
            .iter()
            .map(|domain| domain.trim().to_owned())
            .filter(|domain| !domain.is_empty())
            .collect(),
    })
}

impl WebSearch {
    /// Whether `provider` can search the web.
    pub fn supports(provider: Provider) -> bool {
        matches!(
            provider,
            Provider::Anthropic | Provider::OpenAi | Provider::Gemini | Provider::Xai
        )
    }

    /// Whether replies from `provider` search the web, when the composer asked for it. Asking for a
    /// provider that can't fails the form.
    pub fn choose(provider: Provider, wanted: bool) -> laravel::Result<bool> {
        if wanted && !Self::supports(provider) {
            invalid!(web => t!("chats.errors.web_unsupported"));
        }

        Ok(wanted)
    }

    /// The tool for a reply from `provider`, if it searches the web.
    pub fn tool(&self, provider: Provider, enabled: bool) -> Option<ai::WebSearch> {
        let tool = ai::WebSearch::new().max(self.max);
        let tool = match self.domains.is_empty() {
            true => tool,
            false => tool.allow(self.domains.iter().cloned()),
        };

        (enabled && Self::supports(provider)).then_some(tool)
    }
}
