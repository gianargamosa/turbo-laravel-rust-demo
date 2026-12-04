//! Adding, changing, and removing the sources the support assistant answers from. Each change
//! queues the source to be indexed again.

use laravel::http::UploadedFile;
use laravel::model::{create, update};
use laravel::storage;
use laravel::validation::invalid;

use crate::i18n::t;
use crate::knowledge::{self, IndexKnowledgeSource, KnowledgeFile};
use crate::models::{KnowledgeSource, SourceKind, SourceStatus, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewSource {
    #[validate(required, one_of("text", "file", "url"))]
    pub kind: SourceKind,
    #[validate(required_if(kind, "text"), max_length(255))]
    pub title: Option<String>,
    #[validate(required_if(kind, "text"), max_length(200000))]
    pub body: Option<String>,
    #[validate(required_if(kind, "url"), url, max_length(2048))]
    pub url: Option<String>,
    #[validate(required_if(kind, "file"), max_kilobytes(20480), KnowledgeFile)]
    pub file: Option<UploadedFile>,
}

/// New text for a source. Only the field that matches its kind is used.
#[laravel::input]
#[validate(authenticated)]
pub struct SourceChanges {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(max_length(200000))]
    pub body: Option<String>,
    #[validate(url, max_length(2048))]
    pub url: Option<String>,
}

pub async fn add(user: &User, input: NewSource) -> laravel::Result<KnowledgeSource> {
    let title = input.title.filter(|title| !title.trim().is_empty());

    let source = match input.file.filter(|_| input.kind == SourceKind::File) {
        Some(file) => {
            let mime_type = knowledge::file_type(&file).unwrap_or("text/plain");
            let path = file.store(KnowledgeSource::DIRECTORY).await?;

            create!(KnowledgeSource {
                user_id: Some(user.id),
                title: title.unwrap_or_else(|| file.client_name().to_owned()),
                kind: SourceKind::File,
                path: Some(path),
                file_name: Some(file.client_name()),
                mime_type: Some(mime_type),
                status: SourceStatus::Pending,
                chunks_count: 0,
            })
            .await?
        }
        None => {
            create!(KnowledgeSource {
                user_id: Some(user.id),
                title: title.or_else(|| input.url.clone()).unwrap_or_default(),
                kind: input.kind,
                body: input.body.filter(|_| input.kind == SourceKind::Text),
                url: input.url.filter(|_| input.kind == SourceKind::Url),
                status: SourceStatus::Pending,
                chunks_count: 0,
            })
            .await?
        }
    };

    IndexKnowledgeSource { source: source.clone() }.dispatch().await?;

    Ok(source)
}

pub async fn revise(source: &mut KnowledgeSource, changes: SourceChanges) -> laravel::Result<()> {
    let kind = source.kind;

    match kind {
        SourceKind::Text if changes.body.as_deref().is_none_or(|body| body.trim().is_empty()) => {
            invalid!(body => t!("knowledge.errors.body_required"));
        }
        SourceKind::Url if changes.url.is_none() => invalid!(url => t!("knowledge.errors.url_required")),
        _ => {}
    }

    let body = changes
        .body
        .filter(|_| kind == SourceKind::Text)
        .or(source.body.clone());
    let url = changes.url.filter(|_| kind == SourceKind::Url).or(source.url.clone());

    update!(source {
        title: changes.title,
        body,
        url,
        status: SourceStatus::Pending
    })
    .await?;

    IndexKnowledgeSource { source: source.clone() }.dispatch().await?;

    Ok(())
}

/// Index a source again, such as a page that changed, or one that failed.
pub async fn reindex(source: &mut KnowledgeSource) -> laravel::Result<()> {
    update!(source {
        status: SourceStatus::Pending
    })
    .await?;

    IndexKnowledgeSource { source: source.clone() }.dispatch().await?;

    Ok(())
}

/// Delete a source, and its uploaded file if it has one.
pub async fn remove(source: KnowledgeSource) -> laravel::Result<()> {
    if let Some(path) = &source.path {
        storage::delete(path).await?;
    }

    source.delete().await
}
