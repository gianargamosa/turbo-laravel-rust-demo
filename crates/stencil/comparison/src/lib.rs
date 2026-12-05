//! The chat page every engine renders, as typed data and as the helpers templates call.

use std::collections::BTreeMap;

use serde::Serialize;

#[derive(Serialize)]
pub struct Page {
    pub messages: Vec<Message>,
    pub kinds: BTreeMap<String, String>,
}

#[derive(Serialize)]
pub struct Message {
    pub id: i64,
    pub role: String,
    pub status: String,
    pub pending: bool,
    pub content: String,
    pub attachments: Vec<Attachment>,
    pub citations: Vec<Citation>,
}

#[derive(Serialize)]
pub struct Attachment {
    pub id: i64,
    pub name: String,
    pub mime_type: String,
}

#[derive(Serialize)]
pub struct Citation {
    pub url: String,
    pub title: String,
}

/// 100 messages: questions with two attachments, and answers with three citations.
#[must_use]
pub fn page() -> Page {
    let messages = (0..100)
        .map(|id| {
            let question = id % 2 == 0;
            Message {
                id,
                role: if question { "user" } else { "assistant" }.into(),
                status: if id % 7 == 0 { "failed" } else { "complete" }.into(),
                pending: false,
                content: if question {
                    format!("Question {id}: how do <templates> & \"escaping\" work in Rust?")
                } else {
                    "A fairly long answer that goes on for a while, explaining the details of the engine, \
                     the parser, and the renderer, without anything to escape in it at all."
                        .into()
                },
                attachments: if question {
                    vec![
                        Attachment { id: id * 10, name: "diagram.png".into(), mime_type: "image/png".into() },
                        Attachment { id: id * 10 + 1, name: "notes.pdf".into(), mime_type: "application/pdf".into() },
                    ]
                } else {
                    Vec::new()
                },
                citations: if question {
                    Vec::new()
                } else {
                    ["a?x=1&y=2", "b", "c"]
                        .iter()
                        .zip(["First source", "Second source", "Third source"])
                        .map(|(path, title)| Citation { url: format!("https://example.com/{path}"), title: title.into() })
                        .collect()
                },
            }
        })
        .collect();

    let kinds = [("application/pdf", "PDF"), ("text/csv", "CSV")]
        .into_iter()
        .map(|(mime, kind)| (mime.to_owned(), kind.to_owned()))
        .collect();

    Page { messages, kinds }
}

/// The helpers, shared so every engine does the same work.
#[must_use]
pub fn t(key: &str) -> &str {
    key
}

#[must_use]
pub fn icon(name: &str, class: &str) -> String {
    format!("<svg class=\"{class}\" data-icon=\"{name}\"></svg>")
}

#[must_use]
pub fn route(id: i64) -> String {
    format!("/attachments/{id}")
}

/// Puts the engines' output side by side: whitespace removed, and each engine's spelling of
/// the same escapes made the same.
#[must_use]
pub fn normalize(html: &str) -> String {
    html.replace("&#x2f;", "/")
        .replace("&#x2F;", "/")
        .replace("&#47;", "/")
        .replace("&#x27;", "&#39;")
        .replace("&#x3D;", "=")
        .replace("&#61;", "=")
        .replace("&#34;", "&quot;")
        .replace("&#x22;", "&quot;")
        .replace("&#38;", "&amp;")
        .replace("&#60;", "&lt;")
        .replace("&#62;", "&gt;")
        .split_whitespace()
        .collect()
}
