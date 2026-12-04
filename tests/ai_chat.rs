use ai::{Ai, Message, Provider};
use app::models::Post;
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn answers_one_question(app: Application) {
    let ai = app.swap(Ai::fake().respond("There are two posts."));

    app.command("ai:chat 'How many posts are there?'")
        .await
        .assert_successful()
        .assert_output_contains("There are two posts.");

    ai.assert_prompted(|prompt| {
        prompt.prompt == "How many posts are there?" && prompt.tools == ["search_knowledge", "list_posts", "read_post"]
    });
}

#[laravel::test]
async fn uses_the_chosen_provider_and_model(app: Application) {
    let ai = app.swap(Ai::fake().respond("Hi!"));

    app.command("ai:chat Hello --provider deepseek --model deepseek-pro")
        .await
        .assert_successful()
        .assert_error_output_contains("deepseek · deepseek-pro");

    ai.assert_prompted(|prompt| prompt.provider == Provider::DeepSeek && prompt.model == "deepseek-pro");
}

#[laravel::test]
async fn rejects_an_unknown_provider(app: Application) {
    let ai = app.swap(Ai::fake());

    app.command("ai:chat Hello --provider skynet").await.assert_failed();

    ai.assert_nothing_prompted();
}

#[laravel::test]
async fn keeps_the_conversation_going(app: Application) {
    let ai = app.swap(Ai::fake().respond("Hello!").respond("You said hi."));

    app.command("ai:chat")
        .expects_question("You", "Hi")
        .expects_question("You", "What did I say?")
        .expects_question("You", "")
        .await
        .assert_successful()
        .assert_output_contains("Hello!")
        .assert_output_contains("You said hi.");

    ai.assert_prompted(|prompt| {
        prompt.prompt == "What did I say?" && prompt.messages == [Message::user("Hi"), Message::assistant("Hello!")]
    });
}

#[laravel::test]
async fn reads_posts_with_its_tools(app: Application) -> laravel::Result<()> {
    let older = Post::factory().create().await?;
    let newer = Post::factory().create().await?;
    let response = |output: serde_json::Value| {
        let completed = json!({
            "type": "response.completed",
            "response": { "model": "gpt-6.2-sol", "status": "completed", "output": output, "usage": {} },
        });

        client::response()
            .header("content-type", "text/event-stream")
            .body(format!("data: {completed}\n\n"))
    };
    let call = |id: &str, name: &str, arguments: serde_json::Value| json!({ "type": "function_call", "call_id": id, "name": name, "arguments": arguments.to_string() });
    let reply = json!({ "type": "message", "content": [{ "type": "output_text", "text": "Two posts." }] });
    let http = client::fake().with(
        "api.openai.com/*",
        client::sequence()
            .push(response(json!([
                call("call_1", "list_posts", json!({ "limit": 5 })),
                call("call_2", "read_post", json!({ "id": older.id })),
                call("call_3", "read_post", json!({ "id": 999_999 })),
            ])))
            .push(response(json!([reply]))),
    );

    app.command("ai:chat 'What are the posts about?' --provider openai")
        .await
        .assert_successful()
        .assert_error_output_contains("list_posts")
        .assert_output_contains("Two posts.");

    let input = &http.sent()[1].data()["input"];
    assert_eq!(
        input[4]["output"],
        format!("#{}: {}\n#{}: {}", newer.id, newer.title, older.id, older.title)
    );
    assert_eq!(input[5]["output"], format!("{}\n\n{}", older.title, older.body));
    assert_eq!(input[6]["output"], "There's no post #999999.");

    Ok(())
}
