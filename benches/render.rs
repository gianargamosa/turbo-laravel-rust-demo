use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use serde_json::{Map, Value as Json, json};
use stencil::{Environment, Value};

const STENCIL: &str = r#"<main class="chat">
  @for (message of messages)
    @let id = 'message_' + message.id
    @if (message.role == 'user')
      <div id="{{ id }}" class="flex flex-col items-end gap-2">
        @if (message.attachments)
          <ul class="flex flex-wrap gap-2" aria-label="{{ t('chats.message.attached_files') }}">
            @for (attachment of message.attachments)
              @let url = route('attachments::show', attachment.id)
              <li>
                @if (attachment.mime_type.startsWith('image/'))
                  <a href="{{ url }}" target="_blank"><img src="{{ url }}" alt="{{ attachment.name }}" loading="lazy"></a>
                @else
                  <a href="{{ url }}" class="flex items-center gap-2.5 rounded-xl">
                    <span class="grid size-8">{{ icon('file-text', 'size-4') }}</span>
                    <span class="block truncate">{{ attachment.name }}</span>
                    <span class="text-xs">{{ kinds[attachment.mime_type] ?? t('chats.message.kinds.file') }}</span>
                  </a>
                @endif
              </li>
            @endfor
          </ul>
        @endif
        <p class="rounded-xl bg-muted px-4 py-3" data-pending="{{ message.pending }}">{{ message.content }}</p>
      </div>
    @else
      <div id="{{ id }}" class="{{ message.status == 'failed' ? 'failed' : 'leading-relaxed' }}">
        <div class="markdown">{{ message.content }}</div>
        @if (message.citations)
          <ul class="mt-4 flex flex-wrap gap-2">
            @for (citation of message.citations)
              <li><a href="{{ citation.url }}" title="{{ citation.title }}">{{ loop.index + 1 }}. {{ citation.title }}</a></li>
            @endfor
          </ul>
        @endif
        @switch (message.status)
          @case ('failed')
            <p class="text-destructive">{{ icon('x', 'size-4') }} {{ t('chats.message.failed') }}</p>
          @default
            <p class="sr-only">{{ t('chats.message.done') }}</p>
        @endswitch
      </div>
    @endif
  @endfor
</main>
"#;

const JINJA: &str = r#"<main class="chat">
  {%- for message in messages %}
    {%- set id = 'message_' ~ message.id %}
    {%- if message.role == 'user' %}
      <div id="{{ id }}" class="flex flex-col items-end gap-2">
        {%- if message.attachments %}
          <ul class="flex flex-wrap gap-2" aria-label="{{ t('chats.message.attached_files') }}">
            {%- for attachment in message.attachments %}
              {%- set url = route('attachments::show', attachment.id) %}
              <li>
                {%- if attachment.mime_type is startingwith('image/') %}
                  <a href="{{ url }}" target="_blank"><img src="{{ url }}" alt="{{ attachment.name }}" loading="lazy"></a>
                {%- else %}
                  <a href="{{ url }}" class="flex items-center gap-2.5 rounded-xl">
                    <span class="grid size-8">{{ icon('file-text', 'size-4') }}</span>
                    <span class="block truncate">{{ attachment.name }}</span>
                    <span class="text-xs">{{ kinds[attachment.mime_type] | default(t('chats.message.kinds.file')) }}</span>
                  </a>
                {%- endif %}
              </li>
            {%- endfor %}
          </ul>
        {%- endif %}
        <p class="rounded-xl bg-muted px-4 py-3" data-pending="{{ 'true' if message.pending else 'false' }}">{{ message.content }}</p>
      </div>
    {%- else %}
      <div id="{{ id }}" class="{{ 'failed' if message.status == 'failed' else 'leading-relaxed' }}">
        <div class="markdown">{{ message.content }}</div>
        {%- if message.citations %}
          <ul class="mt-4 flex flex-wrap gap-2">
            {%- for citation in message.citations %}
              <li><a href="{{ citation.url }}" title="{{ citation.title }}">{{ loop.index }}. {{ citation.title }}</a></li>
            {%- endfor %}
          </ul>
        {%- endif %}
        {%- if message.status == 'failed' %}
            <p class="text-destructive">{{ icon('x', 'size-4') }} {{ t('chats.message.failed') }}</p>
        {%- else %}
            <p class="sr-only">{{ t('chats.message.done') }}</p>
        {%- endif %}
      </div>
    {%- endif %}
  {%- endfor %}
</main>
"#;

fn data() -> Map<String, Json> {
    let messages: Vec<Json> = (0..100)
        .map(|i| {
            if i % 2 == 0 {
                json!({
                    "id": i,
                    "role": "user",
                    "pending": false,
                    "content": format!("Question {i}: how do <templates> & \"escaping\" work in Rust?"),
                    "attachments": [
                        { "id": i * 10, "name": "diagram.png", "mime_type": "image/png" },
                        { "id": i * 10 + 1, "name": "notes.pdf", "mime_type": "application/pdf" },
                    ],
                })
            } else {
                json!({
                    "id": i,
                    "role": "assistant",
                    "status": if i % 7 == 0 { "failed" } else { "complete" },
                    "content": "A fairly long answer that goes on for a while, explaining the details of the engine, the parser, and the renderer, without anything to escape in it at all.",
                    "citations": [
                        { "url": "https://example.com/a?x=1&y=2", "title": "First source" },
                        { "url": "https://example.com/b", "title": "Second source" },
                        { "url": "https://example.com/c", "title": "Third source" },
                    ],
                })
            }
        })
        .collect();

    let data = json!({
        "messages": messages,
        "kinds": { "application/pdf": "PDF", "text/csv": "CSV" },
    });
    serde_json::from_value(data).expect("an object")
}

fn stencil_environment() -> Environment {
    let mut environment = Environment::new();
    environment.add_function("t", |args| {
        Ok(Value::from(args[0].as_str().unwrap_or_default().to_owned()))
    });
    environment.add_function("icon", |args| {
        let name = args[0].as_str().unwrap_or_default();
        let class = args.get(1).and_then(Value::as_str).unwrap_or_default();
        Ok(Value::safe(format!(
            "<svg class=\"{class}\" data-icon=\"{name}\"></svg>"
        )))
    });
    environment.add_function("route", |args| {
        let id = args.get(1).and_then(Value::as_json).cloned().unwrap_or_default();
        Ok(Value::from(format!("/attachments/{id}")))
    });
    environment
}

fn jinja_environment() -> minijinja::Environment<'static> {
    use minijinja::value::Value as JinjaValue;

    let mut environment = minijinja::Environment::new();
    environment.add_function("t", |key: String| key);
    environment.add_function("icon", |name: String, class: String| {
        JinjaValue::from_safe_string(format!("<svg class=\"{class}\" data-icon=\"{name}\"></svg>"))
    });
    environment.add_function("route", |_name: String, id: JinjaValue| format!("/attachments/{id}"));
    environment.add_template("chat.html", JINJA).expect("valid");
    environment
}

fn benchmark(c: &mut Criterion) {
    let data = data();

    let stencil = stencil_environment();
    let template = stencil.parse("chat", STENCIL).expect("valid");
    let jinja = jinja_environment();
    let jinja_template = jinja.get_template("chat.html").expect("added");
    let converted = minijinja::Value::from_serialize(&data);

    let ours = stencil.render(&template, &[&data]).expect("renders");
    let theirs = jinja_template.render(&data).expect("renders");
    // MiniJinja also escapes `/`, which HTML doesn't need.
    let squash = |html: &str| {
        html.replace("&#x2f;", "/")
            .replace("&#x27;", "&#39;")
            .split_whitespace()
            .collect::<String>()
    };
    assert_eq!(squash(&ours), squash(&theirs), "both engines render the same page");

    let mut group = c.benchmark_group("chat page, 100 messages");
    group.bench_function("stencil", |b| {
        b.iter(|| stencil.render(&template, &[black_box(&data)]).expect("renders"));
    });
    group.bench_function("minijinja", |b| {
        b.iter(|| jinja_template.render(black_box(&data)).expect("renders"));
    });
    group.bench_function("minijinja, data converted ahead", |b| {
        b.iter(|| jinja_template.render(black_box(&converted)).expect("renders"));
    });
    group.finish();

    let mut group = c.benchmark_group("parse");
    group.bench_function("stencil", |b| {
        b.iter(|| stencil.parse("chat", black_box(STENCIL)).expect("valid"));
    });
    group.bench_function("minijinja", |b| {
        b.iter(|| {
            let mut environment = minijinja::Environment::new();
            environment
                .add_template_owned("chat.html", black_box(JINJA).to_owned())
                .expect("valid");
        });
    });
    group.finish();
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
