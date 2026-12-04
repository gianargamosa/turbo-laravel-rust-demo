use laravel::db::AnyTransaction;

/// Sources the support assistant answers from, split into chunks that are searched both by
/// their words (full text) and by their meaning (pgvector embeddings).
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema().ensure_vector_extension().await?;

    tx.schema()
        .create("knowledge_sources", |table| {
            table.id();
            table.foreign_id("user_id").nullable().constrained().null_on_delete();
            table.string("title");
            table.string("kind");
            table.text("body").nullable();
            table.text("url").nullable();
            table.string("path").nullable();
            table.string("file_name").nullable();
            table.string("mime_type").nullable();
            table.string("status").default("pending");
            table.text("error").nullable();
            table.integer("chunks_count").default(0);
            table.timestamp("indexed_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("knowledge_chunks", |table| {
            table.id();
            table.foreign_id("knowledge_source_id").constrained().cascade_on_delete();
            table.integer("position");
            table.text("content");
            table.vector("embedding", 1536).index();
            table.full_text(["content"]);
        })
        .await
}
