use ai::Ai;
use app::markdown::to_html;
use app::models::{Chat, Message, Role, Status, User};
use laravel::model::create;
use laravel::testing::prelude::*;

#[test]
fn renders_github_flavored_markdown() {
    let html = to_html("## Posts\n\n- **First** post\n- `code`\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n~~old~~");

    assert!(html.contains("<h2>Posts</h2>"), "{html}");
    assert!(html.contains("<li><strong>First</strong> post</li>"), "{html}");
    assert!(html.contains("<code>code</code>"), "{html}");
    assert!(html.contains("<table>"), "{html}");
    assert!(html.contains("<del>old</del>"), "{html}");
}

#[test]
fn a_reply_cant_put_markup_or_scripts_on_the_page() {
    let html = to_html("<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\n[click](javascript:alert(1))");

    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("<img"), "{html}");
    assert!(!html.contains("javascript:"), "{html}");
    assert!(html.contains("&lt;script&gt;"), "{html}");
}

#[laravel::test]
async fn replies_are_shown_as_markdown_and_questions_as_text(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = create!(Chat {
        user: &user,
        title: Some("Posts".to_owned())
    })
    .await?;
    create!(Message {
        chat: &chat,
        role: Role::User,
        content: "**List** the posts",
        status: Status::Done
    })
    .await?;
    create!(Message {
        chat: &chat,
        role: Role::Assistant,
        content: "There are **two**:\n\n1. Hello\n2. World",
        status: Status::Done
    })
    .await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("**List** the posts")
        .assert_see_html("There are <strong>two</strong>:")
        .assert_see_html("<ol>\n<li>Hello</li>");

    Ok(())
}

#[laravel::test]
async fn a_streaming_reply_is_rendered_as_it_arrives(app: Application) -> laravel::Result<()> {
    app.swap(Ai::fake().respond("# Title\n\n- one"));
    let user = User::factory().create().await?;
    let chat = create!(Chat {
        user: &user,
        title: Some("Hi".to_owned())
    })
    .await?;
    create!(Message {
        chat: &chat,
        role: Role::User,
        content: "Hi",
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

    app.get(format!("/chats/{}/messages/{}/reply", chat.id, reply.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see(&format!(
            r#"<turbo-stream action="update" target="message_{}_content">"#,
            reply.id
        ))
        .assert_see("<h1>Title</h1>")
        .assert_see("<li>one</li>");

    Ok(())
}
