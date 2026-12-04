pub mod reindexes;

use laravel::prelude::*;
use laravel::view::View;

use crate::http::{flash, forms};
use crate::i18n::t;
use crate::knowledge::search;
use crate::models::{KnowledgeChunk, KnowledgeSource, User};
use crate::services::knowledge::{self, NewSource, SourceChanges};

#[laravel::query]
pub struct SearchForm {
    #[validate(max_length(500))]
    pub q: Option<String>,
}

/// The sources, and when `q` is given, the passages the assistant would find for it.
pub async fn index(Query(form): Query<SearchForm>) -> laravel::Result<View> {
    let sources = KnowledgeSource::query()
        .order_by(KnowledgeSource::id.desc())
        .get()
        .await?;
    let q = form.q.unwrap_or_default();
    let passages = search(&q, 5).await?;

    Ok(view(
        "knowledge.index",
        data! { section => "knowledge", sources, q, passages },
    ))
}

pub async fn create() -> View {
    view("knowledge.create", data! { section => "knowledge" })
}

/// Add a source and index it in the background.
pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    let input: NewSource = forms::validate(&request, async || Ok(create().await)).await?;
    let source = knowledge::add(&user, input).await?;

    Ok(redirect!(show, &source).with(flash::NOTICE, t!("knowledge.flash.added")))
}

pub async fn show(source: KnowledgeSource) -> laravel::Result<View> {
    let chunks = source.chunks().order_by(KnowledgeChunk::position.asc()).get().await?;

    Ok(view("knowledge.show", data! { section => "knowledge", source, chunks }))
}

pub async fn edit(source: KnowledgeSource) -> View {
    view("knowledge.edit", data! { section => "knowledge", source })
}

/// Change a source, and index it again with its new text.
pub async fn update(mut source: KnowledgeSource, request: Request) -> laravel::Result<Redirect> {
    let changes: SourceChanges = forms::validate(&request, async || Ok(edit(source.clone()).await)).await?;
    knowledge::revise(&mut source, changes).await?;

    Ok(redirect!(show, &source).with(flash::NOTICE, t!("knowledge.flash.saved")))
}

pub async fn destroy(source: KnowledgeSource) -> laravel::Result<Redirect> {
    knowledge::remove(source).await?;

    Ok(redirect!(index).with(flash::NOTICE, t!("knowledge.flash.deleted")))
}
