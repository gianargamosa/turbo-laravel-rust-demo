//! The support assistant, shared by the `/chat` page and the `ai:chat` command.

use ai::{Agent, Message, Provider, Tool, ToolCall, ToolResult, Tools};
use schemars::JsonSchema;
use serde::Deserialize;

use crate::i18n::t;
use crate::knowledge;
use crate::models::Post;

/// Answers customers' questions from the knowledge base, and can read the blog's posts.
#[derive(Debug, Clone, Default)]
pub struct SupportAssistant {
    pub history: Vec<Message>,
    pub provider: Option<Provider>,
    pub model: Option<String>,
    /// Lets the assistant search the web too, when the chat turned it on.
    pub web: Option<ai::WebSearch>,
}

impl SupportAssistant {
    pub fn new(history: Vec<Message>) -> Self {
        Self {
            history,
            ..Self::default()
        }
    }
}

impl Agent for SupportAssistant {
    fn instructions(&self) -> String {
        let grounding = match self.web {
            None => {
                "- Answer only from what the knowledge base says. Don't fill gaps from general knowledge or \
                 guess: when it doesn't cover the question, say you don't know and suggest contacting the \
                 support team."
            }
            Some(_) => {
                "- Answer from the knowledge base first. When it doesn't cover the question, or the question \
                 needs current information, search the web, and say which parts of the answer come from \
                 the web. Don't guess: when neither answers it, say you don't know and suggest contacting \
                 the support team."
            }
        };

        format!(
            "You're the customer support assistant. Answer customers' questions from the knowledge base.\n\n\
             - Before answering a question about the product, its features, pricing, accounts, orders, \
             shipping, refunds, or policies, call search_knowledge. If the passages don't answer it, search \
             again with other words.\n\
             {grounding}\n\
             - End with the titles of the sources you used, as \"Sources: ...\".\n\
             - You can also list and read the blog's posts.\n\
             - Keep answers short and friendly."
        )
    }

    fn messages(&self) -> Vec<Message> {
        self.history.clone()
    }

    fn tools(&self) -> Tools {
        let tools = Tools::new().tool(SearchKnowledge).tool(ListPosts).tool(ReadPost);

        match &self.web {
            Some(search) => tools.provider_tool(search.clone()),
            None => tools,
        }
    }

    fn provider(&self) -> Option<Provider> {
        self.provider
    }

    fn model(&self) -> Option<String> {
        self.model.clone()
    }
}

/// A few words on what a finished tool call found, such as "3 posts" or a post's title.
pub fn summary(call: &ToolCall, result: &ToolResult) -> Option<String> {
    if result.is_error {
        return None;
    }

    match call.name.as_str() {
        "list_posts" => match result.output.lines().filter(|line| line.starts_with('#')).count() {
            1 => Some(t!("chats.step.summary.posts.one")),
            count => Some(t!("chats.step.summary.posts.other", count = count)),
        },
        "read_post" if result.output.starts_with(NO_SUCH_POST) => Some(t!("chats.step.summary.not_found")),
        "read_post" => result.output.lines().next().map(str::to_owned),
        "search_knowledge" if result.output == NOTHING_FOUND => Some(t!("chats.step.summary.nothing_found")),
        "search_knowledge" => {
            let mut titles: Vec<&str> = Vec::new();
            for title in result.output.lines().filter_map(passage_title) {
                if !titles.contains(&title) {
                    titles.push(title);
                }
            }

            Some(titles.join(", "))
        }
        _ => None,
    }
}

const NOTHING_FOUND: &str = "The knowledge base has nothing on this.";

/// How many passages a search returns.
const PASSAGES: usize = 5;

#[derive(Deserialize, JsonSchema)]
pub struct KnowledgeQuery {
    /// What to look for: the customer's question, or a few words such as "refund damaged order".
    pub query: String,
}

/// Searches the knowledge base by words and meaning.
pub struct SearchKnowledge;

impl Tool for SearchKnowledge {
    type Input = KnowledgeQuery;

    fn description(&self) -> &str {
        "Search the knowledge base of help articles, policies, and FAQs. Returns the most relevant \
         passages, best first, each headed by its number and its source's title."
    }

    async fn handle(&self, input: KnowledgeQuery) -> laravel::Result<String> {
        let passages = knowledge::search(&input.query, PASSAGES).await?;

        if passages.is_empty() {
            return Ok(NOTHING_FOUND.into());
        }

        Ok(passages
            .iter()
            .enumerate()
            .map(|(index, passage)| {
                let url = passage
                    .url
                    .as_deref()
                    .map(|url| format!(" <{url}>"))
                    .unwrap_or_default();

                format!("[{}] {}{url}\n{}", index + 1, passage.title, passage.content)
            })
            .collect::<Vec<_>>()
            .join("\n\n---\n\n"))
    }
}

/// The title in a passage's heading, such as `[2] Refund policy <https://..>`.
fn passage_title(line: &str) -> Option<&str> {
    let (number, rest) = line.strip_prefix('[')?.split_once("] ")?;
    number.parse::<usize>().ok()?;

    Some(rest.split(" <").next().unwrap_or(rest))
}

const NO_SUCH_POST: &str = "There's no post";

#[derive(Deserialize, JsonSchema)]
pub struct PostList {
    /// How many of the newest posts to list, from 1 to 20. Defaults to 10.
    pub limit: Option<u64>,
}

/// Lists the newest posts.
pub struct ListPosts;

impl Tool for ListPosts {
    type Input = PostList;

    fn description(&self) -> &str {
        "List the newest posts, with their ids and titles."
    }

    async fn handle(&self, input: PostList) -> laravel::Result<String> {
        let limit = input.limit.unwrap_or(10).clamp(1, 20);
        let posts = Post::query().order_by(Post::id.desc()).limit(limit).get().await?;

        if posts.is_empty() {
            return Ok("There are no posts yet.".into());
        }

        Ok(posts
            .iter()
            .map(|post| format!("#{}: {}", post.id, post.title))
            .collect::<Vec<_>>()
            .join("\n"))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct PostId {
    /// The post's id, as `list_posts` shows it.
    pub id: i64,
}

/// Reads one post in full.
pub struct ReadPost;

impl Tool for ReadPost {
    type Input = PostId;

    fn description(&self) -> &str {
        "Read a post's title and body by its id."
    }

    async fn handle(&self, input: PostId) -> laravel::Result<String> {
        Ok(match Post::find(input.id).await? {
            Some(post) => format!("{}\n\n{}", post.title, post.body),
            None => format!("{NO_SUCH_POST} #{}.", input.id),
        })
    }
}
