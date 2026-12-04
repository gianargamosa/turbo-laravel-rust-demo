pub mod comments;

use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::view::{Html, View};
use turbo::TurboStream;

use crate::http::{flash, forms};
use crate::i18n::t;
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
    let form: PostForm = forms::validate(&request, async || Ok(view("posts.create", ()))).await?;
    let post = create!(Post { ..form }).await?;
    let notice = t!("posts.flash.created");

    if turbo::submitted_from_frame(&request) {
        return Ok(turbo::streams([
            TurboStream::prepend("posts").view("posts._post", data! { post }),
            TurboStream::update("new_post").html(Html::raw("")),
            flash::notice(notice),
        ])
        .into_response());
    }

    Ok(redirect!(show, &post).with(flash::NOTICE, notice).into_response())
}

pub async fn show(post: Post) -> laravel::Result<View> {
    let comments = post.comments().order_by(Comment::id.asc()).get().await?;

    Ok(view("posts.show", data! { post, comments }))
}

pub async fn edit(post: Post) -> View {
    view("posts.edit", data! { post })
}

pub async fn update(mut post: Post, request: Request) -> laravel::Result<Response> {
    let form: PostForm = forms::validate(&request, async || Ok(edit(post.clone()).await)).await?;
    update!(post { ..form }).await?;
    let notice = t!("posts.flash.updated");

    if turbo::submitted_from_frame(&request) {
        return Ok(turbo::streams([
            TurboStream::replace(turbo::dom_id("post", post.id)).view("posts._post", data! { post }),
            flash::notice(notice),
        ])
        .into_response());
    }

    Ok(redirect!(show, &post).with(flash::NOTICE, notice).into_response())
}

pub async fn destroy(post: Post) -> laravel::Result<Redirect> {
    post.delete().await?;

    Ok(redirect!(index).with(flash::NOTICE, t!("posts.flash.deleted")))
}
