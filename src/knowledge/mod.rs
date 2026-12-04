//! The knowledge base the support assistant answers from: sources are split into chunks, each
//! embedded, and searched by both their words and their meaning.

mod chunks;
mod extract;
mod search;

use laravel::broadcast;
use laravel::db::{self, col, values};
use laravel::model::update;
use laravel::queue::{Queueable, job};
use laravel::time::Timestamp;
use turbo::TurboStream;

use crate::models::{KnowledgeSource, SourceStatus};

pub use chunks::split;
pub use extract::{KnowledgeFile, SUPPORTED_FILES, file_type};
pub use search::{Passage, search};

/// How long each embedding is, which the `knowledge_chunks.embedding` column is sized for.
pub const DIMENSIONS: u32 = 1536;

/// How many chunks go to the embeddings API in one request.
const EMBEDDING_BATCH: usize = 64;

/// The private channel pages about the knowledge base listen on.
pub const CHANNEL: &str = "knowledge";

/// Reads a source, splits it into chunks, and embeds them, replacing whatever it had before.
///
/// A source that can't be read or embedded, such as a page that's gone or a PDF of scanned
/// images, is marked failed with the reason, rather than retried, so it can be fixed and indexed
/// again from its page.
#[derive(Queueable)]
pub struct IndexKnowledgeSource {
    pub source: KnowledgeSource,
}

#[job(name = "knowledge.index", timeout = 5.minutes())]
impl IndexKnowledgeSource {
    async fn handle(self) -> laravel::Result<()> {
        let mut source = self.source;

        update!(source {
            status: SourceStatus::Indexing,
            error: None::<String>
        })
        .await?;
        refresh_pages().await;

        if let Err(error) = index(&mut source).await {
            tracing::warn!(source = source.id, %error, "couldn't index a knowledge source");

            update!(source {
                status: SourceStatus::Failed,
                error: Some(error.to_string())
            })
            .await?;
        }

        refresh_pages().await;

        Ok(())
    }
}

async fn index(source: &mut KnowledgeSource) -> laravel::Result<()> {
    let document = extract::read(source).await?;
    let passages = split(&document.text);

    if passages.is_empty() {
        return Err(laravel::Error::msg("there's no text in it to index"));
    }

    let title = document.title.unwrap_or_else(|| source.title.clone());
    let mut embeddings = Vec::with_capacity(passages.len());

    for batch in passages.chunks(EMBEDDING_BATCH) {
        // The title gives each passage the context of what it's from.
        let inputs = batch.iter().map(|passage| format!("{title}\n\n{passage}"));
        embeddings.extend(ai::embeddings(inputs).dimensions(DIMENSIONS).await?);
    }

    db::transaction(async |_tx| {
        db::table("knowledge_chunks")
            .filter(col("knowledge_source_id").eq(source.id))
            .delete()
            .await?;

        let rows: Vec<_> = passages
            .iter()
            .zip(&embeddings)
            .enumerate()
            .map(|(position, (content, embedding))| {
                values! {
                    knowledge_source_id: source.id,
                    position: position as i32,
                    content: content.as_str(),
                    embedding: db::vector(embedding),
                }
            })
            .collect();

        for rows in rows.chunks(500) {
            db::table("knowledge_chunks").insert(rows.to_vec()).await?;
        }

        update!(source {
            title: title.as_str(),
            status: SourceStatus::Ready,
            error: None::<String>,
            chunks_count: passages.len() as i32,
            indexed_at: Some(Timestamp::now())
        })
        .await
    })
    .await
}

/// Ask every open knowledge page to fetch itself again, to show a source's new status.
pub async fn refresh_pages() {
    TurboStream::refresh()
        .broadcast_to_others(broadcast::private(CHANNEL))
        .await;
}
