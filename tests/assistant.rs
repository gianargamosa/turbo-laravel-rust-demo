use std::pin::pin;

use ai::{Ai, Provider};
use app::models::{Chat, Message, Role, Status};
use app::services::assistant::{Assistant, Progress};
use laravel::model::create;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;

async fn conversation() -> laravel::Result<(Chat, Message)> {
    let chat = Chat::factory().create().await?;
    create!(Message {
        chat: &chat,
        role: Role::User,
        content: "What's new?",
        status: Status::Done
    })
    .await?;
    let reply = create!(Message {
        chat: &chat,
        role: Role::Assistant,
        content: "",
        status: Status::Pending
    })
    .await?;

    Ok((chat, reply))
}

async fn write(chat: Chat, reply: Message) -> laravel::Result<Vec<Progress>> {
    let assistant = laravel::resolve::<Assistant>().await?;

    let user = chat.user().first().await?.expect("the chat's user");

    pin!(assistant.write(&user, chat, reply)).try_collect().await
}

#[laravel::test]
async fn it_answers_with_the_configured_provider_and_model(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("Two posts."));
    let (chat, reply) = conversation().await?;

    let progress = write(chat, reply.clone()).await?;

    let Some(Progress::Finished(saved)) = progress.last() else {
        panic!("expected the reply last, got {progress:?}");
    };
    assert_eq!(
        (saved.id, saved.content.as_str(), saved.status),
        (reply.id, "Two posts.", Status::Done)
    );
    assert_eq!(Message::find(reply.id).await?.expect("the reply").content, "Two posts.");

    ai.assert_prompted(|prompt| {
        prompt.prompt == "What's new?"
            && prompt.messages.is_empty()
            && prompt.provider == Provider::Anthropic
            && prompt.model == "claude-opus-5-5"
    });

    Ok(())
}

#[laravel::test]
async fn a_failure_saves_the_reply_as_failed(app: Application) -> laravel::Result<()> {
    app.swap(Ai::fake());
    let (chat, reply) = conversation().await?;

    let progress = write(chat, reply.clone()).await?;

    assert!(matches!(progress.last(), Some(Progress::Finished(saved)) if saved.status == Status::Failed));
    assert_eq!(
        Message::find(reply.id).await?.expect("the reply").status,
        Status::Failed
    );

    Ok(())
}
