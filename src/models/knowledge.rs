use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// Where a source's text comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// Written in the app, such as an article or an FAQ.
    Text,
    /// An uploaded PDF, text, Markdown, CSV, or HTML file.
    File,
    /// A web page, fetched each time the source is indexed.
    Url,
}

/// Whether the assistant can search a source yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    Pending,
    Indexing,
    Ready,
    Failed,
}

/// Something the support assistant answers from. Its text is split into [`KnowledgeChunk`]s
/// when it's indexed.
#[model]
pub struct KnowledgeSource {
    pub id: i64,
    pub user_id: Option<i64>,
    pub title: String,
    pub kind: SourceKind,
    pub body: Option<String>,
    pub url: Option<String>,
    pub path: Option<String>,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub status: SourceStatus,
    pub error: Option<String>,
    pub chunks_count: i32,
    pub indexed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub chunks: HasMany<KnowledgeChunk>,
}

impl KnowledgeSource {
    /// The directory uploaded files are kept in.
    pub const DIRECTORY: &str = "knowledge";

    /// Whether it's waiting to be indexed, or being indexed.
    pub fn is_busy(&self) -> bool {
        matches!(self.status, SourceStatus::Pending | SourceStatus::Indexing)
    }
}

#[factory(KnowledgeSource)]
pub struct KnowledgeSourceFactory;

impl KnowledgeSourceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<KnowledgeSource> {
        create!(KnowledgeSource {
            title: fake.sentence(),
            kind: SourceKind::Text,
            body: Some(fake.paragraph()),
            status: SourceStatus::Pending,
            chunks_count: 0,
        })
    }
}

/// A passage of a source, about a few paragraphs long, with its embedding stored alongside.
#[model]
pub struct KnowledgeChunk {
    pub id: i64,
    pub knowledge_source_id: i64,
    pub position: i32,
    pub content: String,

    #[belongs_to]
    pub knowledge_source: BelongsTo<KnowledgeSource>,
}
