use std::io::{self, Write};

use ai::{Agent, Message, StreamEvent};
use laravel::console::{Console, command};
use laravel::stream::TryStreamExt;

use crate::agents::SupportAssistant;

/// Chat with an AI agent that can read this app's posts.
#[command("ai:chat")]
async fn chat(
    /// Ask one question and exit. Without it, the chat goes on until you send an empty message.
    prompt: Option<String>,
    /// The provider, such as anthropic, openai, gemini, deepseek, groq, mistral, or ollama. Defaults to
    /// AI_PROVIDER.
    #[arg(long)]
    provider: Option<String>,
    /// The model to use instead of the provider's default.
    #[arg(long)]
    model: Option<String>,
    console: &mut Console,
) -> laravel::Result<()> {
    let mut assistant = SupportAssistant {
        history: Vec::new(),
        provider: provider.map(|name| name.parse()).transpose()?,
        model,
        web: None,
    };

    if let Some(prompt) = prompt {
        return reply(&mut assistant, &prompt, console).await;
    }

    console.info("Ask about the posts. Send an empty message to quit.");

    loop {
        let question = console.ask("You").default("").await?;

        if question.trim().is_empty() {
            return Ok(());
        }

        reply(&mut assistant, &question, console).await?;
    }
}

/// Stream the reply to a terminal as it's written. Piped output, and tests, get it in one line.
async fn reply(assistant: &mut SupportAssistant, question: &str, console: &mut Console) -> laravel::Result<()> {
    let mut reply = assistant.prompt(question).stream().await?;
    let streaming = console.is_interactive();
    let mut mid_line = false;

    while let Some(event) = reply.try_next().await? {
        match event {
            StreamEvent::TextDelta(text) if streaming => {
                let mut stdout = io::stdout();
                stdout.write_all(text.as_bytes())?;
                stdout.flush()?;
                mid_line = !text.ends_with('\n');
            }
            StreamEvent::ToolCall(call) => {
                if std::mem::take(&mut mid_line) {
                    console.new_line();
                }
                console.step(format!("{}({})", call.name, call.input));
            }
            StreamEvent::Finished(response) => {
                if streaming {
                    console.new_line();
                } else {
                    console.line(&response.text);
                }

                console.info(format!(
                    "{} · {} · {} in, {} out tokens",
                    response.provider, response.model, response.usage.input_tokens, response.usage.output_tokens
                ));

                assistant.history.push(Message::user(question));
                assistant.history.push(response.message());
            }
            _ => {}
        }
    }

    Ok(())
}
