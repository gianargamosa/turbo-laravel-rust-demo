use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidationError;
use turbo::TurboStream;

use crate::models::{Comment, Post};

#[laravel::input(fills = Comment)]
#[validate(anyone)]
pub struct CommentForm {
    #[validate(required, max_length(2000))]
    pub body: String,
}

pub async fn store(post: Post, request: Request) -> laravel::Result<Response> {
    let form = match request.validate::<CommentForm>().await {
        Ok(form) => form,
        Err(ValidationError::Invalid(errors)) => {
            return Ok(super::show(post)
                .await?
                .with_errors(&errors)
                .with_input(&request)
                .with_status(StatusCode::UNPROCESSABLE_ENTITY)
                .into_response());
        }
        Err(ValidationError::Failed(error)) => return Err(error),
    };

    let comment = create!(Comment { post: &post, ..form }).await?;

    if turbo::wants_stream(&request) {
        return Ok(turbo::streams([
            TurboStream::append("comments").view("posts.comments._comment", data! { post, comment }),
            TurboStream::replace("new_comment").view("posts.comments._form", data! { post }),
        ])
        .into_response());
    }

    Ok(redirect!(super::show, &post).into_response())
}

pub async fn destroy(post: Post, comment: Comment, request: Request) -> laravel::Result<Response> {
    let target = turbo::dom_id("comment", comment.id);

    comment.delete().await?;

    if turbo::wants_stream(&request) {
        return Ok(TurboStream::remove(target).into_response());
    }

    Ok(redirect!(super::show, &post).into_response())
}
