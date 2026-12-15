use laravel::db::seeder;
use laravel::model::create;

use crate::models::{Comment, Post, User};

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    create!(User::factory() {
        name: "Test User",
        email: "test@example.com",
    })
    .await?;

    posts().await?;

    Ok(())
}

#[seeder]
pub async fn posts() -> laravel::Result<()> {
    Post::factory()
        .count(5)
        .has(Post::comments, Comment::factory().count(3))
        .create()
        .await?;

    Ok(())
}
