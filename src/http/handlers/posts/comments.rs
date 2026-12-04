use laravel::model::create;
use laravel::prelude::*;
use turbo::TurboStream;

use crate::http::{flash, forms};
use crate::i18n::t;
use crate::models::{Comment, Post};

#[laravel::input(fills = Comment)]
#[validate(anyone)]
pub struct CommentForm {
    #[validate(required, max_length(2000))]
    pub body: String,
}

pub async fn store(post: Post, request: Request) -> laravel::Result<Response> {
    let form: CommentForm = forms::validate(&request, async || super::show(post.clone()).await).await?;
    let comment = create!(Comment { post: &post, ..form }).await?;
    let notice = t!("posts.comments.flash.added");

    if turbo::wants_stream(&request) {
        return Ok(turbo::streams([
            TurboStream::append("comments").view("posts.comments._comment", data! { post, comment }),
            TurboStream::replace("new_comment").view("posts.comments._form", data! { post }),
            flash::notice(notice),
        ])
        .into_response());
    }

    Ok(redirect!(super::show, &post)
        .with(flash::NOTICE, notice)
        .into_response())
}

pub async fn destroy(post: Post, comment: Comment, request: Request) -> laravel::Result<Response> {
    let target = turbo::dom_id("comment", comment.id);

    comment.delete().await?;

    let notice = t!("posts.comments.flash.deleted");

    if turbo::wants_stream(&request) {
        return Ok(turbo::streams([TurboStream::remove(target), flash::notice(notice)]).into_response());
    }

    Ok(redirect!(super::show, &post)
        .with(flash::NOTICE, notice)
        .into_response())
}
