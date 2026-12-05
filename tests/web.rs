use ai::Ai;
use app::models::{Chat, Message, Role, Status, User};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

fn openai() -> Application {
    app::testing::configure().with_env("AI_PROVIDER", "openai").create()
}

async fn chat(user: &User, web: bool) -> laravel::Result<Chat> {
    create!(Chat {
        user,
        title: None::<String>,
        web,
    })
    .await
}

async fn latest_reply() -> laravel::Result<Message> {
    Ok(Message::query()
        .filter(Message::role.eq(Role::Assistant))
        .order_by(Message::id.desc())
        .first()
        .await?
        .expect("the reply"))
}

#[laravel::test]
async fn the_composer_offers_web_with_the_models_that_can(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, false).await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_html(r#"name="web""#)
        .assert_see_html(r#"provider-param="anthropic" aria-checked="true""#)
        .assert_see_html(r#"data-model-picker-web-param="true""#)
        .assert_see_html(r#"data-model-picker-web-param="false""#);

    Ok(())
}

#[laravel::test]
async fn turning_on_web_lets_the_reply_search_the_web(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("It's sunny."));
    let user = User::factory().create().await?;
    let chat = chat(&user, false).await?;

    app.post(format!("/chats/{}/messages", chat.id))
        .acting_as(&user)
        .form([("content", "What's the weather?"), ("web", "on")])
        .await
        .assert_redirect();
    let reply = latest_reply().await?;
    app.get(format!("/chats/{}/messages/{}/reply", chat.id, reply.id))
        .acting_as(&user)
        .await
        .assert_ok();

    assert!(Chat::find(chat.id).await?.expect("the chat").web);
    ai.assert_prompted(|prompt| prompt.instructions.contains("search the web"));

    Ok(())
}

#[laravel::test]
async fn without_web_the_reply_sticks_to_the_knowledge_base(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("I don't know."));
    let user = User::factory().create().await?;
    let chat = chat(&user, true).await?;

    app.post(format!("/chats/{}/messages", chat.id))
        .acting_as(&user)
        .form([("content", "What's the weather?")])
        .await
        .assert_redirect();
    let reply = latest_reply().await?;
    app.get(format!("/chats/{}/messages/{}/reply", chat.id, reply.id))
        .acting_as(&user)
        .await
        .assert_ok();

    assert!(!Chat::find(chat.id).await?.expect("the chat").web);
    ai.assert_prompted(|prompt| !prompt.instructions.contains("search the web"));

    Ok(())
}

#[laravel::test]
async fn a_model_that_cant_search_the_web_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, false).await?;

    app.post(format!("/chats/{}/messages", chat.id))
        .acting_as(&user)
        .form([("content", "Hi"), ("provider", "deepseek"), ("web", "on")])
        .await
        .assert_invalid(&["web"]);

    app.assert_database_count("messages", 0).await;

    Ok(())
}

#[laravel::test(app = openai)]
async fn the_pages_a_reply_cites_are_saved_and_shown(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, true).await?;
    create!(Message {
        chat: &chat,
        role: Role::User,
        content: "What's new in Rust?",
        status: Status::Done,
    })
    .await?;
    let reply = create!(Message {
        chat: &chat,
        role: Role::Assistant,
        content: "",
        status: Status::Pending,
    })
    .await?;
    let completed = json!({
        "type": "response.completed",
        "response": {
            "model": "gpt-6.2-sol",
            "status": "completed",
            "usage": {},
            "output": [{
                "type": "message",
                "content": [{
                    "type": "output_text",
                    "text": "Rust 2.0 is out.",
                    "annotations": [{ "type": "url_citation", "url": "https://blog.rust-lang.org/", "title": "Rust Blog" }],
                }],
            }],
        },
    });
    let http = client::fake().prevent_stray_requests().with(
        "api.openai.com/*",
        client::response()
            .header("content-type", "text/event-stream")
            .body(format!("data: {completed}\n\n")),
    );

    app.get(format!("/chats/{}/messages/{}/reply", chat.id, reply.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_html(r#"href="https://blog.rust-lang.org/""#)
        .assert_see("Rust Blog");

    assert_eq!(http.sent()[0].data()["tools"][3]["type"], "web_search");
    let saved = Message::find(reply.id).await?.expect("the reply");
    assert_eq!(saved.citations.0.len(), 1);
    assert_eq!(saved.citations.0[0].title.as_deref(), Some("Rust Blog"));

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_see_html(r#"href="https://blog.rust-lang.org/""#);

    Ok(())
}
