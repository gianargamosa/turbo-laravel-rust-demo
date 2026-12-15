use app::models::{Comment, Post, User};
use app::seeders;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_database_seeder_creates_the_test_user_and_posts_with_comments(app: Application) -> laravel::Result<()> {
    app.seed(seeders::database).await;

    assert_eq!(User::all().await?.len(), 1);
    assert_eq!(Post::all().await?.len(), 5);
    assert_eq!(Comment::all().await?.len(), 15);

    Ok(())
}
