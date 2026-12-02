pub mod comments;

use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidationError};
use laravel::view::{Html, View};
use turbo::TurboStream;

use crate::models::{Comment, Post};

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct PostForm {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(required)]
    pub body: String,
}

pub async fn index() -> laravel::Result<View> {
    let posts = Post::query().order_by(Post::id.desc()).get().await?;

    Ok(view("posts.index", data! { posts }))
}

pub async fn create() -> View {
    view("posts.create", ())
}

pub async fn store(request: Request) -> laravel::Result<Response> {
    let form = match request.validate::<PostForm>().await {
        Ok(form) => form,
        Err(ValidationError::Invalid(errors)) => return Ok(invalid(view("posts.create", ()), &errors, &request)),
        Err(ValidationError::Failed(error)) => return Err(error),
    };

    let post = create!(Post { ..form }).await?;

    if turbo::submitted_from_frame(&request) {
        return Ok(turbo::streams([
            TurboStream::prepend("posts").view("posts._post", data! { post }),
            TurboStream::update("new_post").html(Html::raw("")),
        ])
        .into_response());
    }

    Ok(redirect!(show, &post).into_response())
}

pub async fn show(post: Post) -> laravel::Result<View> {
    let comments = post.comments().order_by(Comment::id.asc()).get().await?;

    Ok(view("posts.show", data! { post, comments }))
}

pub async fn edit(post: Post) -> View {
    view("posts.edit", data! { post })
}

pub async fn update(mut post: Post, request: Request) -> laravel::Result<Response> {
    let form = match request.validate::<PostForm>().await {
        Ok(form) => form,
        Err(ValidationError::Invalid(errors)) => {
            return Ok(invalid(view("posts.edit", data! { post }), &errors, &request));
        }
        Err(ValidationError::Failed(error)) => return Err(error),
    };

    update!(post { ..form }).await?;

    if turbo::submitted_from_frame(&request) {
        return Ok(TurboStream::replace(turbo::dom_id("post", post.id))
            .view("posts._post", data! { post })
            .into_response());
    }

    Ok(redirect!(show, &post).into_response())
}

pub async fn destroy(post: Post) -> laravel::Result<Redirect> {
    post.delete().await?;

    Ok(redirect!(index))
}

/// Turbo replaces the form in place only when the response is a 4xx...
fn invalid(form: View, errors: &InvalidInput, request: &Request) -> Response {
    form.with_errors(errors)
        .with_input(request)
        .with_status(StatusCode::UNPROCESSABLE_ENTITY)
        .into_response()
}
