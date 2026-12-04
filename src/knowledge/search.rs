use std::collections::HashMap;

use laravel::db;
use serde::Serialize;

use super::DIMENSIONS;
use crate::models::KnowledgeChunk;

/// How many matches each kind of search contributes before they're combined.
const CANDIDATES: u64 = 20;

/// How similar in meaning a chunk must be to count as a match. Unrelated text scores around 0.1
/// with OpenAI's embeddings.
const MIN_SIMILARITY: f64 = 0.25;

/// Reciprocal rank fusion's constant: higher flattens the difference between ranks.
const FUSION_K: f64 = 60.0;

/// A passage the search found, with the source it's from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Passage {
    pub source_id: i64,
    pub title: String,
    pub url: Option<String>,
    pub content: String,
}

/// The `limit` passages that best answer `query`, best first.
///
/// Two searches run: one by words, which finds exact terms such as product names and error
/// codes, and one by meaning, which finds passages that answer the question in other words. Each
/// ranks its matches, and a passage's score adds up `1 / (60 + rank)` over both, so passages that
/// both searches find rank highest. If the query can't be embedded, the search falls back to
/// words alone.
pub async fn search(query: &str, limit: usize) -> laravel::Result<Vec<Passage>> {
    let query = query.trim();

    if query.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }

    let ranked = fuse([by_words(query).await?, by_meaning(query).await?], limit);
    let chunks = KnowledgeChunk::query()
        .filter(KnowledgeChunk::id.is_in(&ranked))
        .with(KnowledgeChunk::knowledge_source)
        .get()
        .await?;

    Ok(ranked
        .iter()
        .filter_map(|id| chunks.iter().find(|chunk| chunk.id == *id))
        .filter_map(|chunk| {
            let source = chunk.knowledge_source.try_loaded()?;

            Some(Passage {
                source_id: source.id,
                title: source.title.clone(),
                url: source.url.clone(),
                content: chunk.content.clone(),
            })
        })
        .collect())
}

/// Chunks containing any of the query's words, those with the most and rarest first.
async fn by_words(query: &str) -> laravel::Result<Vec<i64>> {
    let words: Vec<String> = query
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();

    if words.is_empty() {
        return Ok(Vec::new());
    }

    // Any word may match: a question's words are rarely all in the passage that answers it.
    let search = db::search(["content"], words.join(" or ")).websearch();

    db::table("knowledge_chunks")
        .filter(search.clone())
        .order_by(search)
        .limit(CANDIDATES)
        .pluck::<i64>("id")
        .await
}

/// Chunks closest in meaning to the query.
async fn by_meaning(query: &str) -> laravel::Result<Vec<i64>> {
    let embedding = match ai::embeddings([query]).dimensions(DIMENSIONS).await {
        Ok(response) => response,
        Err(error) => {
            tracing::warn!(%error, "couldn't embed a knowledge search, so it's searching by words only");
            return Ok(Vec::new());
        }
    };

    db::table("knowledge_chunks")
        .similar_to("embedding", embedding.first(), MIN_SIMILARITY)
        .limit(CANDIDATES)
        .pluck::<i64>("id")
        .await
}

/// Combine rankings with reciprocal rank fusion, keeping the best `limit`.
fn fuse<const N: usize>(rankings: [Vec<i64>; N], limit: usize) -> Vec<i64> {
    let mut scores: HashMap<i64, f64> = HashMap::new();

    for ranking in &rankings {
        for (rank, id) in ranking.iter().enumerate() {
            *scores.entry(*id).or_default() += 1.0 / (FUSION_K + rank as f64 + 1.0);
        }
    }

    let mut ids: Vec<(i64, f64)> = scores.into_iter().collect();
    ids.sort_by(|(a_id, a), (b_id, b)| b.total_cmp(a).then(a_id.cmp(b_id)));

    ids.into_iter().take(limit).map(|(id, _)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::fuse;

    #[test]
    fn chunks_both_searches_find_rank_first() {
        assert_eq!(fuse([vec![1, 2, 3], vec![3, 4]], 3), [3, 1, 2]);
        assert_eq!(fuse([vec![], vec![7, 8]], 5), [7, 8]);
        assert!(fuse([vec![], vec![]], 5).is_empty());
    }
}
