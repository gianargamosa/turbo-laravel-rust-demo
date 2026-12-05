use ai::Ai;
use app::models::{Chat, KnowledgeSource, Message, Post, Role, SourceStatus, Status, User};
use laravel::broadcast;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;
use turbo::testing::TurboRequests;

async fn chat(user: &User, title: Option<&str>) -> laravel::Result<Chat> {
    create!(Chat {
        user,
        title: title.map(str::to_owned),
    })
    .await
}

async fn message(chat: &Chat, role: Role, content: &str, status: Status) -> laravel::Result<Message> {
    create!(Message {
        chat,
        role,
        content,
        status
    })
    .await
}

async fn messages(chat: &Chat) -> laravel::Result<Vec<Message>> {
    chat.messages().order_by(Message::id.asc()).get().await
}

fn reply_url(reply: &Message) -> String {
    format!("/chats/{}/messages/{}/reply", reply.chat_id, reply.id)
}

fn openai() -> Application {
    app::testing::configure().with_env("AI_PROVIDER", "openai").create()
}

#[laravel::test]
async fn without_chats_a_first_one_is_started_and_opened(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let response = app.get("/chats").acting_as(&user).await;

    let chats = user.chats().get().await?;
    assert_eq!(chats.len(), 1);
    response.assert_redirect_to(format!("/chats/{}", chats[0].id));

    app.get("/chats").acting_as(&user).await;
    assert_eq!(user.chats().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn an_empty_chat_greets_the_user_by_first_name(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { name: "Taylor Otwell" }).await?;
    let chat = chat(&user, None).await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("Hi Taylor, how can I help today?");

    Ok(())
}

#[laravel::test]
async fn the_newest_chat_opens_first(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    chat(&user, Some("Older")).await?;
    let newer = chat(&user, Some("Newer")).await?;

    app.get("/chats")
        .acting_as(&user)
        .await
        .assert_redirect_to(format!("/chats/{}", newer.id));

    Ok(())
}

#[laravel::test]
async fn starting_a_chat_creates_one_and_opens_it(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let response = app.post("/chats").acting_as(&user).await;

    let chats = user.chats().get().await?;
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].title, None);
    response.assert_redirect_to(format!("/chats/{}", chats[0].id));

    Ok(())
}

#[laravel::test]
async fn a_chat_shows_its_own_messages_and_lists_every_chat(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let open = chat(&user, Some("What's new?")).await?;
    let other = chat(&user, Some("Another chat")).await?;
    message(&open, Role::User, "What's new?", Status::Done).await?;
    message(&open, Role::Assistant, "Two posts.", Status::Done).await?;
    message(&other, Role::User, "Somewhere else", Status::Done).await?;

    app.get(format!("/chats/{}", open.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_view_is("chats.show")
        .assert_see_in_order(&["Another chat", "What's new?", "Two posts."])
        .assert_dont_see("Somewhere else")
        .assert_see_html(r#"aria-current="page""#)
        .assert_see_html(r#"<turbo-frame id="new_message">"#)
        .assert_see_html(r#"data-chat-target="submit" disabled>"#);

    Ok(())
}

#[laravel::test]
async fn the_first_message_names_the_chat(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, None).await?;

    let response = app
        .post(format!("/chats/{}/messages", chat.id))
        .acting_as(&user)
        .turbo()
        .in_turbo_frame("new_message")
        .form([("content", "What's new?")])
        .await;

    let [question, reply] = messages(&chat).await?.try_into().expect("two messages");
    assert_eq!(
        (question.role, question.content.as_str(), question.status),
        (Role::User, "What's new?", Status::Done)
    );
    assert_eq!(
        (reply.role, reply.content.as_str(), reply.status),
        (Role::Assistant, "", Status::Pending)
    );
    let chat = Chat::find(chat.id).await?.expect("the chat");
    assert_eq!(chat.title.as_deref(), Some("What's new?"));

    response
        .assert_ok()
        .assert_header("content-type", turbo::STREAM_FORMAT)
        .assert_see_html(r#"<turbo-stream action="append" target="messages">"#)
        .assert_see_html(&format!(r#"{}"></turbo-stream-source>"#, reply_url(&reply)))
        .assert_see_html(r#"<turbo-stream action="replace" target="new_message">"#)
        .assert_see_html(&format!(
            r##"<turbo-stream action="update" targets="#chat_title, #chat_{}_title">"##,
            chat.id
        ));

    Ok(())
}

#[laravel::test]
async fn later_messages_keep_the_title(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, Some("Hi")).await?;

    app.post(format!("/chats/{}/messages", chat.id))
        .acting_as(&user)
        .turbo()
        .form([("content", "What's new?")])
        .await
        .assert_ok()
        .assert_dont_see_html("chat_title");

    assert_eq!(
        Chat::find(chat.id).await?.expect("the chat").title.as_deref(),
        Some("Hi")
    );

    Ok(())
}

#[laravel::test]
async fn an_empty_or_long_message_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, None).await?;
    let url = format!("/chats/{}/messages", chat.id);

    app.post(&url)
        .acting_as(&user)
        .turbo()
        .form([("content", "")])
        .await
        .assert_unprocessable()
        .assert_view_is("chats.show")
        .assert_see_html(r#"<turbo-frame id="new_message">"#)
        .assert_see("Write a message or attach a file.")
        .assert_nothing_reported();
    app.post(&url)
        .acting_as(&user)
        .turbo()
        .form([("content", "a".repeat(2001))])
        .await
        .assert_unprocessable()
        .assert_see_html(r#"data-chat-target="submit">"#);

    assert!(messages(&chat).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn without_turbo_sending_redirects_back(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, None).await?;

    app.post(format!("/chats/{}/messages", chat.id))
        .acting_as(&user)
        .form([("content", "Hi")])
        .await
        .assert_redirect_to(format!("/chats/{}", chat.id));

    Ok(())
}

#[laravel::test]
async fn the_reply_streams_into_the_page_with_only_its_chats_history(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let ai = app.swap(Ai::fake().respond("There are two posts."));
    let chat = chat(&user, Some("Hi")).await?;
    let other = self::chat(&user, Some("Elsewhere")).await?;
    message(&chat, Role::User, "Hi", Status::Done).await?;
    message(&other, Role::User, "Somewhere else", Status::Done).await?;
    message(&chat, Role::Assistant, "Hello!", Status::Done).await?;
    message(&chat, Role::User, "What's new?", Status::Done).await?;
    let reply = message(&chat, Role::Assistant, "", Status::Pending).await?;
    let id = reply.id;

    app.get(reply_url(&reply))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header("content-type", "text/event-stream")
        .assert_see("data: <turbo-stream")
        .assert_see(&format!(
            r#"<turbo-stream action="update" target="message_{id}_content">"#
        ))
        .assert_see(&format!(r#"<turbo-stream action="replace" target="message_{id}">"#))
        .assert_see("There are two posts.")
        .assert_dont_see("turbo-stream-source");

    let reply = Message::find(id).await?.expect("the reply");
    assert_eq!(
        (reply.content.as_str(), reply.status),
        ("There are two posts.", Status::Done)
    );

    ai.assert_prompted(|prompt| {
        prompt.prompt == "What's new?"
            && prompt.messages == [ai::Message::user("Hi"), ai::Message::assistant("Hello!")]
            && prompt.tools == ["search_knowledge", "list_posts", "read_post"]
    });

    Ok(())
}

#[laravel::test]
async fn a_reply_is_only_found_in_its_own_chat(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let ai = app.swap(Ai::fake());
    let other = chat(&user, None).await?;
    let reply = message(&chat(&user, None).await?, Role::Assistant, "", Status::Pending).await?;

    app.get(format!("/chats/{}/messages/{}/reply", other.id, reply.id))
        .acting_as(&user)
        .await
        .assert_not_found();

    ai.assert_nothing_prompted();

    Ok(())
}

#[laravel::test]
async fn replies_are_escaped(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    app.swap(Ai::fake().respond("<script>alert(1)</script>"));
    let chat = chat(&user, None).await?;
    message(&chat, Role::User, "Hi", Status::Done).await?;
    let reply = message(&chat, Role::Assistant, "", Status::Pending).await?;

    app.get(reply_url(&reply))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_dont_see_html("<script>")
        .assert_see_html("&lt;script&gt;alert(1)&lt;/script&gt;");

    Ok(())
}

#[laravel::test]
async fn a_finished_reply_is_not_written_again(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let ai = app.swap(Ai::fake());
    let reply = message(
        &chat(&user, None).await?,
        Role::Assistant,
        "Already done.",
        Status::Done,
    )
    .await?;

    app.get(reply_url(&reply))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see(&format!(
            r#"<turbo-stream action="replace" target="message_{}">"#,
            reply.id
        ))
        .assert_see("Already done.");

    ai.assert_nothing_prompted();

    Ok(())
}

#[laravel::test]
async fn a_reply_being_written_elsewhere_is_left_alone(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let ai = app.swap(Ai::fake());
    let reply = message(&chat(&user, None).await?, Role::Assistant, "", Status::Streaming).await?;

    app.get(reply_url(&reply))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_dont_see("turbo-stream");

    ai.assert_nothing_prompted();
    assert_eq!(
        Message::find(reply.id).await?.expect("the reply").status,
        Status::Streaming
    );

    Ok(())
}

#[laravel::test]
async fn a_failed_reply_is_marked_failed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    app.swap(Ai::fake());
    let chat = chat(&user, None).await?;
    message(&chat, Role::User, "Hi", Status::Done).await?;
    let reply = message(&chat, Role::Assistant, "", Status::Pending).await?;

    app.get(reply_url(&reply))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("couldn't be finished")
        .assert_reported::<ai::Error>();

    assert_eq!(
        Message::find(reply.id).await?.expect("the reply").status,
        Status::Failed
    );

    Ok(())
}

#[laravel::test(app = openai)]
async fn tool_calls_show_as_steps_that_finish(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, None).await?;
    message(&chat, Role::User, "What's in post 7?", Status::Done).await?;
    let reply = message(&chat, Role::Assistant, "", Status::Pending).await?;
    let id = reply.id;
    let response = |output: serde_json::Value| {
        let completed = json!({
            "type": "response.completed",
            "response": { "model": "gpt-6.2-sol", "status": "completed", "output": output, "usage": {} },
        });

        client::response()
            .header("content-type", "text/event-stream")
            .body(format!("data: {completed}\n\n"))
    };
    let _http = client::fake().prevent_stray_requests().with(
        "api.openai.com/*",
        client::sequence()
            .push(response(json!([{
                "type": "function_call", "call_id": "call-7", "name": "read_post", "arguments": r#"{"id":7}"#,
            }])))
            .push(response(json!([{
                "type": "message", "content": [{ "type": "output_text", "text": "There's no post 7." }],
            }]))),
    );

    app.get(reply_url(&reply))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_html(&format!(
            r#"<turbo-stream action="append" target="message_{id}_steps">"#
        ))
        .assert_see_html(&format!(
            r#"<turbo-stream action="replace" target="message_{id}_step_call7">"#
        ))
        .assert_see("Reading post #7")
        .assert_see("Read post #7")
        .assert_see_html(r#"<span class="ml-2 text-muted-foreground">Not found</span>"#)
        .assert_see("no post 7.");

    Ok(())
}

#[laravel::test]
async fn help_explains_the_assistant(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/help")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_view_is("help.show")
        .assert_see("What the assistant can do");

    Ok(())
}

#[laravel::test]
async fn the_sidebar_starts_with_a_new_chat_and_marks_the_open_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings")
        .acting_as(&user)
        .await
        .assert_see_in_order(&["New Chat", "Knowledge", "Channels", "Chats"])
        .assert_dont_see_html(r#"size-[18px] text-foreground/80 shrink-0 lucide lucide-file-text"#)
        .assert_see_in_order(&["Help &amp; Support", r#"aria-current="page""#, "Settings"])
        .assert_see_html(r#"data-controller="sidebar""#)
        .assert_see("Sign out");

    Ok(())
}

#[laravel::test]
async fn deleting_a_chat_deletes_its_messages(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, Some("Hi")).await?;
    let kept = self::chat(&user, Some("Kept")).await?;
    message(&chat, Role::User, "Hi", Status::Done).await?;

    app.delete(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .turbo()
        .await
        .assert_redirect_to("/chats");

    assert!(Chat::find(chat.id).await?.is_none());
    assert!(Message::query().get().await?.is_empty());
    assert!(Chat::find(kept.id).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn the_sidebar_lists_only_the_users_chats(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let mine = chat(&user, Some("Mine")).await?;
    chat(&stranger, Some("Theirs")).await?;

    app.get(format!("/chats/{}", mine.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("Mine")
        .assert_dont_see("Theirs")
        .assert_see(&user.name);

    Ok(())
}

#[laravel::test]
async fn someone_elses_chat_is_not_found(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake());
    let owner = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let chat = chat(&owner, Some("Private")).await?;
    message(&chat, Role::User, "Secret", Status::Done).await?;
    let reply = message(&chat, Role::Assistant, "", Status::Pending).await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.post(format!("/chats/{}/messages", chat.id))
        .acting_as(&stranger)
        .turbo()
        .form([("content", "Hi")])
        .await
        .assert_not_found();
    app.get(reply_url(&reply)).acting_as(&stranger).await.assert_not_found();
    app.delete(format!("/chats/{}", chat.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();

    assert!(Chat::find(chat.id).await?.is_some());
    assert_eq!(messages(&chat).await?.len(), 2);
    assert_eq!(
        Message::find(reply.id).await?.expect("the reply").status,
        Status::Pending
    );
    ai.assert_nothing_prompted();

    Ok(())
}

#[laravel::test]
async fn deleting_a_chat_asks_in_a_dialog_first(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, Some("Trip to Lisbon")).await?;
    self::chat(&user, None).await?;

    let page = app.get(format!("/chats/{}", chat.id)).acting_as(&user).await;
    page.assert_ok()
        .assert_see_html(
            r#"data-turbo-confirm="“Trip to Lisbon” and its messages will be deleted. This can&#039;t be undone.""#,
        )
        .assert_see_html(r#"data-confirm-title="Delete chat?" data-confirm-button="Delete chat""#)
        .assert_see_html(r#"data-turbo-confirm="This chat will be deleted. This can&#039;t be undone.""#)
        .assert_see_html(r#"<dialog data-controller="confirm""#);

    Ok(())
}

#[laravel::test]
async fn chat_changes_reach_the_owner_s_other_sidebars(_app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();
    let user = User::factory().create().await?;

    let mut chat = chat(&user, None).await?;
    let id = chat.id;
    update!(chat {
        title: Some("Trip to Lisbon")
    })
    .await?;
    chat.delete().await?;

    let records = broadcasts.broadcast_named(turbo::BROADCAST_EVENT);
    let messages: Vec<&str> = records
        .iter()
        .map(|record| record.payload["message"].as_str().unwrap())
        .collect();

    assert_eq!(records.len(), 3);
    assert!(
        records
            .iter()
            .all(|record| record.channels == [format!("private-users.{}.chats", user.id)])
    );
    assert!(messages[0].contains(r#"action="prepend" target="sidebar_chats""#));
    assert!(messages[0].contains(&format!(r#"id="sidebar_chat_{id}""#)));
    assert!(messages[1].contains(&format!(r#"action="update" target="chat_{id}_title""#)));
    assert!(messages[1].contains("Trip to Lisbon"));
    assert!(messages[2].contains(&format!(r#"action="remove" target="sidebar_chat_{id}""#)));

    Ok(())
}

#[laravel::test]
async fn the_sidebar_follows_the_user_s_chats(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user, Some("Trip to Lisbon")).await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_html(r#"<div id="sidebar_chats""#)
        .assert_see_html(&format!(r#"id="sidebar_chat_{}""#, chat.id))
        .assert_see_html(&format!("users.{}.chats", user.id));

    Ok(())
}

#[laravel::test]
async fn an_empty_chat_suggests_questions_about_the_newest_knowledge(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = create!(Chat { user_id: user.id }).await?;
    create!(Post::factory() { title: "Shipping in December" }).await?;
    for title in ["Oldest policy", "Shipping times", "Warranty", "Refund policy"] {
        create!(KnowledgeSource::factory() { title, status: SourceStatus::Ready }).await?;
    }
    create!(KnowledgeSource::factory() { title: "Still indexing", status: SourceStatus::Indexing }).await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "What does the knowledge base say about “Refund policy”?",
            "What does the knowledge base say about “Warranty”?",
            "What does the knowledge base say about “Shipping times”?",
        ])
        .assert_see_html(r#"data-action="chat#ask""#)
        .assert_dont_see("Oldest policy")
        .assert_dont_see("Shipping in December")
        .assert_dont_see("Still indexing");

    Ok(())
}

#[laravel::test]
async fn a_chat_with_messages_or_no_content_suggests_nothing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let empty = create!(Chat { user_id: user.id }).await?;

    app.get(format!("/chats/{}", empty.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_dont_see_html(r#"data-action="chat#ask""#);

    create!(Post::factory() { title: "Shipping in December" }).await?;
    app.get(format!("/chats/{}", empty.id))
        .acting_as(&user)
        .await
        .assert_dont_see_html(r#"data-action="chat#ask""#);

    create!(KnowledgeSource::factory() { title: "Refund policy", status: SourceStatus::Ready }).await?;
    let mut chat = create!(Chat { user_id: user.id }).await?;
    chat.ask("Hello?".into(), &[]).await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_dont_see("What does the knowledge base say about “Refund policy”?");

    Ok(())
}

#[laravel::test]
async fn help_suggests_questions_about_the_app_s_content(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/help")
        .acting_as(&user)
        .await
        .assert_see("Add knowledge sources");

    create!(KnowledgeSource::factory() { title: "Refund policy", status: SourceStatus::Ready }).await?;

    app.get("/help")
        .acting_as(&user)
        .await
        .assert_see("What does the knowledge base say about “Refund policy”?")
        .assert_dont_see("Add knowledge sources");

    Ok(())
}
