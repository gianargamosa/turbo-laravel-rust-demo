use ai::Ai;
use app::models::{Attachment, Chat, Message, Role, Status, User};
use laravel::http::client::Attachment as Upload;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use turbo::testing::TurboRequests;

async fn chat(user: &User) -> laravel::Result<Chat> {
    create!(Chat {
        user,
        title: None::<String>
    })
    .await
}

fn url(chat: &Chat) -> String {
    format!("/chats/{}/messages", chat.id)
}

async fn attachments() -> laravel::Result<Vec<Attachment>> {
    Attachment::query().order_by(Attachment::id.asc()).get().await
}

#[laravel::test]
async fn files_are_sent_with_a_message_and_shown_with_it(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    app.post(url(&chat))
        .acting_as(&user)
        .turbo()
        .attach("files[]", Upload::fake_image("cat.png", 40, 30))
        .attach("files[]", Upload::from_data("# Notes\n", "notes.md"))
        .form([("content", "What are these?")])
        .await
        .assert_ok()
        .assert_see_html(r#"alt="cat.png""#)
        .assert_see("notes.md")
        .assert_see("Markdown")
        .assert_see("What are these?");

    let [image, notes] = attachments().await?.try_into().expect("two attachments");
    let question = Message::find(image.message_id).await?.expect("the question");

    assert_eq!(
        (question.content.as_str(), question.role),
        ("What are these?", Role::User)
    );
    assert_eq!(
        (image.name.as_str(), image.mime_type.as_str()),
        ("cat.png", "image/png")
    );
    assert_eq!(
        (notes.name.as_str(), notes.mime_type.as_str()),
        ("notes.md", "text/markdown")
    );
    assert!(image.path.starts_with(&format!("chats/{}/", chat.id)));
    disk.assert_exists(&image.path).await;
    disk.assert_contents(&notes.path, "# Notes\n").await;

    Ok(())
}

#[laravel::test]
async fn a_message_may_be_only_files_and_names_the_chat_after_the_first(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    app.post(url(&chat))
        .acting_as(&user)
        .turbo()
        .attach("files[]", Upload::from_data("a,b\n1,2\n", "totals.csv"))
        .await
        .assert_ok()
        .assert_dont_see_html("bg-[#f4f4f3] px-4 py-3");

    let chat = Chat::find(chat.id).await?.expect("the chat");
    assert_eq!(chat.title.as_deref(), Some("totals.csv"));

    Ok(())
}

#[laravel::test]
async fn only_images_pdfs_and_text_files_of_up_to_5_mb_are_accepted(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;
    let send = |upload: Upload| app.post(url(&chat)).acting_as(&user).turbo().attach("files[]", upload);

    send(Upload::from_data("MZ", "setup.exe"))
        .await
        .assert_unprocessable()
        .assert_see("Attach images (JPEG, PNG, GIF, WebP), PDFs, or text, Markdown, or CSV files.");
    // Named like an image, but its contents aren't one.
    send(Upload::fake("photo.png", 1)).await.assert_unprocessable();
    send(Upload::fake("huge.txt", 6_000)).await.assert_unprocessable();

    let mut six = app.post(url(&chat)).acting_as(&user).turbo();
    for number in 0..6 {
        six = six.attach("files[]", Upload::from_data("hi", format!("{number}.txt")));
    }
    six.await.assert_unprocessable();

    app.post(url(&chat))
        .acting_as(&user)
        .turbo()
        .form([("content", "")])
        .await
        .assert_unprocessable()
        .assert_see("Write a message or attach a file.");

    assert!(attachments().await?.is_empty());
    app.assert_database_count("messages", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_provider_that_reads_only_images_is_sent_only_images(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let user = create!(User::factory() { ai_provider: Some("deepseek".to_owned()) }).await?;
    let chat = chat(&user).await?;

    app.post(url(&chat))
        .acting_as(&user)
        .attach("files[]", Upload::from_data("Notes", "notes.txt"))
        .await
        .assert_invalid(&["files"]);
    app.assert_database_count("messages", 0).await;

    app.post(url(&chat))
        .acting_as(&user)
        .turbo()
        .attach("files[]", Upload::fake_image("cat.png", 4, 4))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn the_assistant_reads_the_question_and_earlier_files(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let ai = app.swap(Ai::fake().respond("A cat, then your notes."));
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    app.post(url(&chat))
        .acting_as(&user)
        .turbo()
        .attach("files[]", Upload::fake_image("cat.png", 4, 4))
        .form([("content", "What is this?")])
        .await
        .assert_ok();
    let first = Message::query()
        .filter(Message::role.eq(Role::User))
        .first()
        .await?
        .expect("the question");
    Message::query()
        .filter(Message::status.eq(Status::Pending))
        .update_values(laravel::db::values! { status: Status::Done, content: "A cat." })
        .await?;

    app.post(url(&chat))
        .acting_as(&user)
        .turbo()
        .attach("files[]", Upload::from_data("# Notes", "notes.md"))
        .form([("content", "And this?")])
        .await
        .assert_ok();
    let reply = Message::query()
        .filter(Message::status.eq(Status::Pending))
        .first()
        .await?
        .expect("the reply");

    app.get(format!("/chats/{}/messages/{}/reply", chat.id, reply.id))
        .acting_as(&user)
        .await
        .assert_ok();

    let [image, notes] = attachments().await?.try_into().expect("two attachments");
    ai.assert_prompted(|prompt| {
        prompt.prompt == "And this?"
            && prompt.attachments == [notes.to_ai()]
            && prompt.messages[0] == ai::Message::user("What is this?").with_attachments([image.to_ai()])
            && image.message_id == first.id
    });

    Ok(())
}

#[laravel::test]
async fn files_are_shown_only_to_the_chats_owner(app: Application) -> laravel::Result<()> {
    storage::fake("local")?;
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    app.post(url(&chat))
        .acting_as(&user)
        .turbo()
        .attach("files[]", Upload::from_data("# Notes\n", "notes.md"))
        .await
        .assert_ok();
    let attachment = &attachments().await?[0];
    let file = format!("/attachments/{}", attachment.id);

    app.get(&file)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header("content-type", "text/markdown")
        .assert_see("# Notes");
    app.get(&file)
        .acting_as(&User::factory().create().await?)
        .await
        .assert_not_found();
    app.get(&file).await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn deleting_a_chat_deletes_its_files(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    app.post(url(&chat))
        .acting_as(&user)
        .turbo()
        .attach("files[]", Upload::fake_image("cat.png", 4, 4))
        .await
        .assert_ok();
    let path = attachments().await?[0].path.clone();

    app.delete(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    disk.assert_missing(&path).await;
    assert!(attachments().await?.is_empty());

    Ok(())
}
