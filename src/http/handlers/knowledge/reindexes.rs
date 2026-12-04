use laravel::prelude::*;

use crate::http::flash;
use crate::i18n::t;
use crate::models::KnowledgeSource;
use crate::services::knowledge;

/// Index a source again, such as a page that changed, or one that failed.
pub async fn store(mut source: KnowledgeSource) -> laravel::Result<Redirect> {
    knowledge::reindex(&mut source).await?;

    Ok(redirect!(super::show, &source).with(flash::NOTICE, t!("knowledge.flash.reindexing")))
}
