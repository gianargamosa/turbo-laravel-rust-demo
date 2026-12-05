use ai::{Ai, Provider};
use app::models::{Chat, Message, Role, User};
use laravel::model::create;
use laravel::testing::prelude::*;

fn openai_without_gemini() -> Application {
    app::testing::configure()
        .with_env("AI_PROVIDER", "openai")
        .with_env("GEMINI_API_KEY", "")
        .create()
}

fn with_groq() -> Application {
    app::testing::configure()
        .with_env("GROQ_API_KEY", "groq-key")
        .with_env("MISTRAL_API_KEY", "")
        .create()
}

async fn chat(user: &User) -> laravel::Result<Chat> {
    create!(Chat {
        user,
        title: None::<String>
    })
    .await
}

/// Ask in `chat`, picking `provider` in the composer when given, and let the faked AI write the
/// reply, so it records which provider answered.
async fn ask(app: &Application, user: &User, chat: &Chat, provider: Option<&str>) -> laravel::Result<()> {
    let mut form = vec![("content", "Hi")];
    form.extend(provider.map(|provider| ("provider", provider)));

    app.post(format!("/chats/{}/messages", chat.id))
        .acting_as(user)
        .form(form)
        .await
        .assert_redirect();

    let reply = Message::query()
        .filter(Message::role.eq(Role::Assistant))
        .order_by(Message::id.desc())
        .first()
        .await?
        .expect("the reply");
    app.get(format!("/chats/{}/messages/{}/reply", chat.id, reply.id))
        .acting_as(user)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn the_composer_offers_every_provider_with_its_model(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            r#"name="provider" value="openai""#,
            r#"role="menu""#,
            "Anthropic",
            "claude-opus-5-5",
            "OpenAI",
            "gpt-6.2-sol",
            "Gemini",
            "No API key",
            "DeepSeek",
        ])
        .assert_see_html(r#"provider-param="openai" aria-checked="true""#)
        .assert_see_html(r#"provider-param="anthropic" aria-checked="false""#)
        .assert_see_html(r#"provider-param="gemini" aria-checked="false" disabled"#);

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn the_picked_model_answers_and_the_chat_keeps_it(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("Hello!"));
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    ask(&app, &user, &chat, Some("deepseek")).await?;
    ai.assert_prompted(|prompt| prompt.provider == Provider::DeepSeek && prompt.model == "deepseek-flash");

    let chat = Chat::find(chat.id).await?.expect("the chat");
    assert_eq!(chat.ai_provider.as_deref(), Some("deepseek"));
    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_see_html(r#"name="provider" value="deepseek""#);

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn each_chat_keeps_its_own_model(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("Hello!"));
    let user = User::factory().create().await?;
    let first = chat(&user).await?;
    let second = chat(&user).await?;

    ask(&app, &user, &first, Some("deepseek")).await?;
    ask(&app, &user, &second, Some("anthropic")).await?;
    ask(&app, &user, &first, None).await?;

    ai.assert_prompted(|prompt| prompt.provider == Provider::Anthropic);
    assert_eq!(
        ai.prompts().last().map(|prompt| prompt.provider),
        Some(Provider::DeepSeek)
    );

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn new_chats_start_with_the_model_picked_last(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    ask(&app, &user, &chat(&user).await?, Some("deepseek")).await?;

    let user = User::find(user.id).await?.expect("the user");
    assert_eq!(user.ai_provider.as_deref(), Some("deepseek"));
    app.get(format!("/chats/{}", chat(&user).await?.id))
        .acting_as(&user)
        .await
        .assert_see_html(r#"name="provider" value="deepseek""#);

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn chats_without_a_pick_use_the_default(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("Hello!"));
    let user = User::factory().create().await?;

    ask(&app, &user, &chat(&user).await?, None).await?;

    ai.assert_prompted(|prompt| prompt.provider == Provider::OpenAi && prompt.model == "gpt-6.2-sol");

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn a_model_without_a_key_cant_be_picked(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    for provider in ["gemini", "skynet"] {
        app.post(format!("/chats/{}/messages", chat.id))
            .acting_as(&user)
            .form([("content", "Hi"), ("provider", provider)])
            .await
            .assert_invalid(&["provider"]);
    }

    app.assert_database_count("messages", 0).await;
    assert_eq!(User::find(user.id).await?.expect("the user").ai_provider, None);

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn a_pick_whose_key_is_gone_falls_back_to_the_default(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("Hello!"));
    let user = create!(User::factory() { ai_provider: Some("gemini".to_owned()) }).await?;
    let chat = create!(Chat {
        user: &user,
        ai_provider: Some("gemini".to_owned())
    })
    .await?;

    ask(&app, &user, &chat, None).await?;

    ai.assert_prompted(|prompt| prompt.provider == Provider::OpenAi);

    Ok(())
}

#[laravel::test(app = with_groq)]
async fn providers_beyond_the_main_four_appear_once_they_have_a_key(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("Hello!"));
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_see_in_order(&["DeepSeek", "Groq", "openai/gpt-oss-120b"])
        .assert_dont_see("Mistral");

    ask(&app, &user, &chat, Some("groq")).await?;
    ai.assert_prompted(|prompt| prompt.provider == Provider::Groq && prompt.model == "openai/gpt-oss-120b");

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn a_pick_is_kept_before_anything_is_asked(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = chat(&user).await?;

    app.put(format!("/chats/{}/model", chat.id))
        .acting_as(&user)
        .header("x-requested-with", "XMLHttpRequest")
        .header("accept", "application/json, application/vnd.api+json")
        .json(json!({ "provider": "deepseek" }))
        .await
        .assert_status(204);

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_see_html(r#"name="provider" value="deepseek""#);
    let user = User::find(user.id).await?.expect("the user");
    assert_eq!(user.ai_provider.as_deref(), Some("deepseek"));

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn a_pick_that_cant_search_turns_web_search_off(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let chat = create!(Chat { user: &user, web: true }).await?;

    app.put(format!("/chats/{}/model", chat.id))
        .acting_as(&user)
        .form([("provider", "deepseek")])
        .await
        .assert_status(204);

    assert!(!Chat::find(chat.id).await?.expect("the chat").web);

    Ok(())
}

#[laravel::test(app = openai_without_gemini)]
async fn only_the_owner_can_pick_a_model_with_a_key(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let chat = chat(&user).await?;

    app.put(format!("/chats/{}/model", chat.id))
        .acting_as(&user)
        .form([("provider", "gemini")])
        .await
        .assert_invalid(&["provider"]);
    app.put(format!("/chats/{}/model", chat.id))
        .acting_as(&stranger)
        .form([("provider", "deepseek")])
        .await
        .assert_not_found();

    assert_eq!(Chat::find(chat.id).await?.expect("the chat").ai_provider, None);

    Ok(())
}
