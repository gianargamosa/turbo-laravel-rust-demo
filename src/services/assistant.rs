use ai::{
    Agent, AgentResponse, AiConfig, AnthropicConfig, AzureOpenAiConfig, DeepSeekConfig, GeminiConfig, GroqConfig,
    MistralConfig, OpenAiConfig, OpenRouterConfig, Provider, StreamEvent, ToolCall, ToolResult, XaiConfig,
};
use laravel::config::Section;
use laravel::container::singleton;
use laravel::db::Json;
use laravel::model::update;
use laravel::prelude::Inject;
use laravel::stream::{Stream, TryStreamExt, try_stream};

use crate::agents::SupportAssistant;
use serde::Serialize;

use crate::models::{Chat, Citation, Message, Status, User};
use crate::services::web::WebSearch;

/// Writes the blog assistant's replies in chats, with the provider chosen in each chat's composer
/// and that provider's configured model.
#[derive(Debug, Clone)]
pub struct Assistant {
    default: Provider,
    options: Vec<ProviderOption>,
    web: WebSearch,
}

/// A provider a chat may use, as the composer offers it.
#[derive(Debug, Clone, Serialize)]
pub struct ProviderOption {
    pub provider: Provider,
    pub label: &'static str,
    /// Its logo, by its name in LobeHub's icons.
    pub logo: &'static str,
    pub model: String,
    /// Whether the app has an API key for it.
    pub available: bool,
    /// Whether it can search the web.
    pub web: bool,
}

/// How a reply is coming along.
#[derive(Debug)]
pub enum Progress {
    /// More of the reply's text.
    Text(String),
    /// The assistant started using a tool.
    Calling(ToolCall),
    /// A tool the assistant called answered.
    Called(ToolCall, ToolResult),
    /// The reply cites a web page, once per page.
    Cited(Citation),
    /// The reply, saved as done, or as failed with whatever text it had.
    Finished(Message),
}

/// The providers the composer always lists. Others appear once they have a key.
const LISTED: [Provider; 4] = [
    Provider::Anthropic,
    Provider::OpenAi,
    Provider::Gemini,
    Provider::DeepSeek,
];

#[singleton]
async fn assistant(config: Section<AiConfig>, web: Inject<WebSearch>) -> laravel::Result<Assistant> {
    let default: Provider = config.provider.parse()?;
    let config = laravel::config();
    let option = |provider, label, logo, key: &Option<String>, model: &str| ProviderOption {
        provider,
        label,
        logo,
        model: model.to_owned(),
        available: key.as_deref().is_some_and(|key| !key.is_empty()),
        web: WebSearch::supports(provider),
    };
    let anthropic = config.section::<AnthropicConfig>();
    let openai = config.section::<OpenAiConfig>();
    let gemini = config.section::<GeminiConfig>();
    let deepseek = config.section::<DeepSeekConfig>();
    let azure = config.section::<AzureOpenAiConfig>();
    let groq = config.section::<GroqConfig>();
    let mistral = config.section::<MistralConfig>();
    let openrouter = config.section::<OpenRouterConfig>();
    let xai = config.section::<XaiConfig>();
    // Azure also needs its endpoint.
    let azure_key = azure
        .key
        .clone()
        .filter(|_| azure.url.as_deref().is_some_and(|url| !url.is_empty()));

    let options = [
        option(
            Provider::Anthropic,
            "Anthropic",
            "claude-color",
            &anthropic.key,
            &anthropic.model,
        ),
        option(Provider::OpenAi, "OpenAI", "openai", &openai.key, &openai.model),
        option(Provider::Gemini, "Gemini", "gemini-color", &gemini.key, &gemini.model),
        option(
            Provider::DeepSeek,
            "DeepSeek",
            "deepseek-color",
            &deepseek.key,
            &deepseek.model,
        ),
        option(
            Provider::AzureOpenAi,
            "Azure OpenAI",
            "azure-color",
            &azure_key,
            &azure.model,
        ),
        option(Provider::Groq, "Groq", "groq", &groq.key, &groq.model),
        option(
            Provider::Mistral,
            "Mistral",
            "mistral-color",
            &mistral.key,
            &mistral.model,
        ),
        option(
            Provider::OpenRouter,
            "OpenRouter",
            "openrouter-color",
            &openrouter.key,
            &openrouter.model,
        ),
        option(Provider::Xai, "xAI", "xai", &xai.key, &xai.model),
    ];

    Ok(Assistant {
        default,
        options: options
            .into_iter()
            .filter(|option| option.available || LISTED.contains(&option.provider))
            .collect(),
        web: (*web).clone(),
    })
}

impl Assistant {
    /// Every provider, with whether the app can use it.
    pub fn options(&self) -> &[ProviderOption] {
        &self.options
    }

    pub fn option(&self, provider: Provider) -> Option<&ProviderOption> {
        self.options.iter().find(|option| option.provider == provider)
    }

    /// The provider called `name`, if the app can use it.
    pub fn available(&self, name: &str) -> Option<&ProviderOption> {
        let provider: Provider = name.parse().ok()?;

        self.option(provider).filter(|option| option.available)
    }

    pub fn is_available(&self, provider: Provider) -> bool {
        self.option(provider).is_some_and(|option| option.available)
    }

    /// The provider that answers in `chat`: the one chosen in it, or else the one `user` chose last,
    /// while the app still has its key, and otherwise the default.
    pub fn provider_for(&self, chat: &Chat, user: &User) -> Provider {
        [&chat.ai_provider, &user.ai_provider]
            .into_iter()
            .flatten()
            .filter_map(|name| name.parse().ok())
            .find(|provider| self.is_available(*provider))
            .unwrap_or(self.default)
    }

    /// The model the app is configured to use with `provider`.
    pub fn model(&self, provider: Provider) -> &str {
        self.option(provider).map_or("", |option| &option.model)
    }

    /// Write `reply` with the chat's provider, answering the question before it in `chat` with the
    /// chat's earlier messages as history.
    ///
    /// The reply is saved when it finishes. If the agent fails, the failure is reported and the reply is
    /// saved as failed, so a reader who left mid-reply still finds it finished when they're back.
    pub fn write(
        &self,
        user: &User,
        chat: Chat,
        mut reply: Message,
    ) -> impl Stream<Item = laravel::Result<Progress>> + use<> {
        let provider = self.provider_for(&chat, user);
        let agent = SupportAssistant {
            history: Vec::new(),
            provider: Some(provider),
            model: Some(self.model(provider).to_owned()),
            web: self.web.tool(provider, chat.web),
        };

        try_stream! {
            let mut history: Vec<ai::Message> = chat
                .messages()
                .filter(Message::id.lt(reply.id))
                .filter(Message::status.eq(Status::Done))
                .with(Message::attachments)
                .order_by(Message::id.asc())
                .get()
                .await?
                .iter()
                .map(ai::Message::from)
                .collect();
            let question = history.pop().unwrap_or_else(|| ai::Message::user(""));
            let agent = SupportAssistant { history, ..agent };

            let mut text = String::new();
            let mut calls: Vec<ToolCall> = Vec::new();
            let mut citations: Vec<Citation> = Vec::new();
            let outcome: laravel::Result<AgentResponse> = match agent.prompt(question.content).attachments(question.attachments).stream().await {
                Err(error) => Err(error),
                Ok(mut events) => loop {
                    match events.try_next().await {
                        Err(error) => break Err(error),
                        Ok(None) => break Err(laravel::Error::msg("the reply stream ended before the reply finished")),
                        Ok(Some(StreamEvent::Finished(response))) => break Ok(response),
                        Ok(Some(StreamEvent::TextDelta(delta))) => {
                            text.push_str(&delta);
                            yield Progress::Text(delta);
                        }
                        Ok(Some(StreamEvent::ToolCall(call))) => {
                            calls.push(call.clone());
                            yield Progress::Calling(call);
                        }
                        Ok(Some(StreamEvent::Citation(citation))) => {
                            let citation = Citation::from(citation);
                            citations.push(citation.clone());
                            yield Progress::Cited(citation);
                        }
                        Ok(Some(StreamEvent::ToolResult(result))) => {
                            if let Some(call) = calls.iter().find(|call| call.id == result.id) {
                                yield Progress::Called(call.clone(), result);
                            }
                        }
                        Ok(Some(_)) => {}
                    }
                },
            };

            let (content, status) = match outcome {
                Ok(response) => {
                    citations = response.citations.into_iter().map(Citation::from).collect();
                    (response.text, Status::Done)
                }
                Err(error) => {
                    laravel::report(error);
                    (text, Status::Failed)
                }
            };
            let citations = Json(citations);
            update!(reply { content, status, citations }).await?;

            yield Progress::Finished(reply);
        }
    }
}
