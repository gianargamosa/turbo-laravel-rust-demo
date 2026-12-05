use std::collections::HashMap;
use std::hint::black_box;

use askama::Template as _;
use criterion::{Criterion, criterion_group, criterion_main};
use sailfish::TemplateOnce as _;
use serde_json::{Map, Value as Json};
use stencil_comparison::{Page, icon, normalize, route, t};

const STENCIL: &str = r#"<main class="chat">
  @for (message of messages)
    @let id = 'message_' + message.id
    @if (message.role == 'user')
      <div id="{{ id }}" class="flex flex-col items-end gap-2">
        @if (message.attachments)
          <ul class="flex flex-wrap gap-2" aria-label="{{ t('chats.message.attached_files') }}">
            @for (attachment of message.attachments)
              @let url = route(attachment.id)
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
              {%- set url = route(attachment.id) %}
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

const TERA: &str = r#"<main class="chat">
  {%- for message in messages %}
    {%- set id = "message_" ~ message.id %}
    {%- if message.role == "user" %}
      <div id="{{ id }}" class="flex flex-col items-end gap-2">
        {%- if message.attachments %}
          <ul class="flex flex-wrap gap-2" aria-label="{{ t(key="chats.message.attached_files") }}">
            {%- for attachment in message.attachments %}
              {%- set url = route(id=attachment.id) %}
              <li>
                {%- if attachment.mime_type is starting_with("image/") %}
                  <a href="{{ url }}" target="_blank"><img src="{{ url }}" alt="{{ attachment.name }}" loading="lazy"></a>
                {%- else %}
                  <a href="{{ url }}" class="flex items-center gap-2.5 rounded-xl">
                    <span class="grid size-8">{{ icon(name="file-text", class="size-4") | safe }}</span>
                    <span class="block truncate">{{ attachment.name }}</span>
                    <span class="text-xs">{% if attachment.mime_type in kinds %}{{ kinds[attachment.mime_type] }}{% else %}{{ t(key="chats.message.kinds.file") }}{% endif %}</span>
                  </a>
                {%- endif %}
              </li>
            {%- endfor %}
          </ul>
        {%- endif %}
        <p class="rounded-xl bg-muted px-4 py-3" data-pending="{{ message.pending }}">{{ message.content }}</p>
      </div>
    {%- else %}
      <div id="{{ id }}" class="{% if message.status == "failed" %}failed{% else %}leading-relaxed{% endif %}">
        <div class="markdown">{{ message.content }}</div>
        {%- if message.citations %}
          <ul class="mt-4 flex flex-wrap gap-2">
            {%- for citation in message.citations %}
              <li><a href="{{ citation.url }}" title="{{ citation.title }}">{{ loop.index }}. {{ citation.title }}</a></li>
            {%- endfor %}
          </ul>
        {%- endif %}
        {%- if message.status == "failed" %}
            <p class="text-destructive">{{ icon(name="x", class="size-4") | safe }} {{ t(key="chats.message.failed") }}</p>
        {%- else %}
            <p class="sr-only">{{ t(key="chats.message.done") }}</p>
        {%- endif %}
      </div>
    {%- endif %}
  {%- endfor %}
</main>
"#;

const HANDLEBARS: &str = r#"<main class="chat">
  {{#each messages}}
    {{#if (eq role "user")}}
      <div id="message_{{id}}" class="flex flex-col items-end gap-2">
        {{#if attachments}}
          <ul class="flex flex-wrap gap-2" aria-label="{{t "chats.message.attached_files"}}">
            {{#each attachments}}
              <li>
                {{#if (starts_with mime_type "image/")}}
                  <a href="{{route id}}" target="_blank"><img src="{{route id}}" alt="{{name}}" loading="lazy"></a>
                {{else}}
                  <a href="{{route id}}" class="flex items-center gap-2.5 rounded-xl">
                    <span class="grid size-8">{{{icon "file-text" "size-4"}}}</span>
                    <span class="block truncate">{{name}}</span>
                    <span class="text-xs">{{#with (lookup @root.kinds mime_type)}}{{this}}{{else}}{{t "chats.message.kinds.file"}}{{/with}}</span>
                  </a>
                {{/if}}
              </li>
            {{/each}}
          </ul>
        {{/if}}
        <p class="rounded-xl bg-muted px-4 py-3" data-pending="{{pending}}">{{content}}</p>
      </div>
    {{else}}
      <div id="message_{{id}}" class="{{#if (eq status "failed")}}failed{{else}}leading-relaxed{{/if}}">
        <div class="markdown">{{content}}</div>
        {{#if citations}}
          <ul class="mt-4 flex flex-wrap gap-2">
            {{#each citations}}
              <li><a href="{{url}}" title="{{title}}">{{add @index 1}}. {{title}}</a></li>
            {{/each}}
          </ul>
        {{/if}}
        {{#if (eq status "failed")}}
            <p class="text-destructive">{{{icon "x" "size-4"}}} {{t "chats.message.failed"}}</p>
        {{else}}
            <p class="sr-only">{{t "chats.message.done"}}</p>
        {{/if}}
      </div>
    {{/if}}
  {{/each}}
</main>
"#;

#[derive(askama::Template)]
#[template(path = "chat.askama.html")]
struct AskamaChat<'a> {
    page: &'a Page,
}

#[derive(sailfish::TemplateOnce)]
#[template(path = "chat.stpl")]
struct SailfishChat<'a> {
    page: &'a Page,
}

fn stencil_environment() -> stencil::Environment {
    use stencil::Value;

    let mut environment = stencil::Environment::new();
    environment.add_function("t", |args| Ok(args[0].clone()));
    environment.add_function("icon", |args| {
        let name = args[0].as_str().unwrap_or_default();
        let class = args.get(1).and_then(Value::as_str).unwrap_or_default();
        Ok(Value::safe(icon(name, class)))
    });
    environment.add_function("route", |args| Ok(Value::from(route(args[0].as_i64().unwrap_or_default()))));
    environment
}

fn minijinja2() -> minijinja::Environment<'static> {
    use minijinja::value::Value;

    let mut environment = minijinja::Environment::new();
    environment.add_function("t", |key: Value| key);
    environment.add_function("icon", |name: &str, class: &str| Value::from_safe_string(icon(name, class)));
    environment.add_function("route", route);
    environment.add_template("chat.html", JINJA).expect("valid");
    environment
}

fn minijinja3() -> minijinja3::Environment<'static> {
    use minijinja3::value::Value;

    let mut environment = minijinja3::Environment::new();
    environment.add_function("t", |key: Value| key);
    environment.add_function("icon", |name: &str, class: &str| Value::from_safe_string(icon(name, class)));
    environment.add_function("route", route);
    environment.add_template("chat.html", JINJA).expect("valid");
    environment
}

fn tera() -> tera::Tera {
    use tera::Value;

    let text = |args: &HashMap<String, Value>, name: &str| args.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut tera = tera::Tera::default();
    tera.register_function("t", move |args: &HashMap<String, Value>| Ok(Value::from(t(&text(args, "key")).to_owned())));
    tera.register_function("icon", move |args: &HashMap<String, Value>| Ok(Value::from(icon(&text(args, "name"), &text(args, "class")))));
    tera.register_function("route", |args: &HashMap<String, Value>| {
        Ok(Value::from(route(args.get("id").and_then(Value::as_i64).unwrap_or_default())))
    });
    tera.add_raw_template("chat.html", TERA).expect("valid");
    tera
}

handlebars::handlebars_helper!(hb_t: |key: str| t(key).to_owned());
handlebars::handlebars_helper!(hb_icon: |name: str, class: str| icon(name, class));
handlebars::handlebars_helper!(hb_route: |id: i64| route(id));
handlebars::handlebars_helper!(hb_starts_with: |text: str, prefix: str| text.starts_with(prefix));
handlebars::handlebars_helper!(hb_add: |a: i64, b: i64| a + b);

fn handlebars() -> handlebars::Handlebars<'static> {
    let mut handlebars = handlebars::Handlebars::new();
    handlebars.register_helper("t", Box::new(hb_t));
    handlebars.register_helper("icon", Box::new(hb_icon));
    handlebars.register_helper("route", Box::new(hb_route));
    handlebars.register_helper("starts_with", Box::new(hb_starts_with));
    handlebars.register_helper("add", Box::new(hb_add));
    handlebars.register_template_string("chat", HANDLEBARS).expect("valid");
    handlebars
}

fn benchmark(c: &mut Criterion) {
    let page = stencil_comparison::page();
    let Json::Object(data) = serde_json::to_value(&page).expect("serializes") else { unreachable!() };
    let data: Map<String, Json> = data;

    let stencil = stencil_environment();
    let stencil_template = stencil.parse("chat", STENCIL).expect("valid");
    let jinja2 = minijinja2();
    let jinja2_template = jinja2.get_template("chat.html").expect("added");
    let jinja2_data = minijinja::Value::from_serialize(&data);
    let jinja3 = minijinja3();
    let jinja3_template = jinja3.get_template("chat.html").expect("added");
    let jinja3_data = minijinja3::Value::from(minijinja3::value::Serde(&data));
    let tera = tera();
    let tera_context = tera::Context::from_serialize(&page).expect("serializes");
    let handlebars = handlebars();
    let handlebars_context = handlebars::Context::wraps(&page).expect("serializes");

    let expected = normalize(&stencil.render(&stencil_template, &[&data]).expect("renders"));
    let rendered = [
        ("minijinja 2", jinja2_template.render(&jinja2_data).expect("renders")),
        ("minijinja 3", jinja3_template.render(&jinja3_data).expect("renders")),
        ("tera", tera.render("chat.html", &tera_context).expect("renders")),
        ("handlebars", handlebars.render_with_context("chat", &handlebars_context).expect("renders")),
        ("askama", AskamaChat { page: &page }.render().expect("renders")),
        ("sailfish", SailfishChat { page: &page }.render_once().expect("renders")),
    ];
    for (engine, html) in rendered {
        let html = normalize(&html);
        let at = expected.bytes().zip(html.bytes()).take_while(|(a, b)| a == b).count();
        assert!(
            html == expected,
            "{engine} renders different HTML at byte {at}:\n  stencil: {}\n  {engine}: {}",
            &expected[at.saturating_sub(80)..(at + 80).min(expected.len())],
            &html[at.saturating_sub(80)..(at + 80).min(html.len())],
        );
    }

    let mut group = c.benchmark_group("render");
    group.bench_function("stencil", |b| b.iter(|| stencil.render(&stencil_template, &[black_box(&data)]).expect("renders")));
    group.bench_function("minijinja 2", |b| b.iter(|| jinja2_template.render(black_box(&jinja2_data)).expect("renders")));
    group.bench_function("minijinja 2, from serde data", |b| b.iter(|| jinja2_template.render(black_box(&data)).expect("renders")));
    group.bench_function("minijinja 3", |b| b.iter(|| jinja3_template.render(black_box(&jinja3_data)).expect("renders")));
    group.bench_function("tera", |b| b.iter(|| tera.render("chat.html", black_box(&tera_context)).expect("renders")));
    group.bench_function("handlebars", |b| {
        b.iter(|| handlebars.render_with_context("chat", black_box(&handlebars_context)).expect("renders"));
    });
    group.bench_function("askama (compiled)", |b| b.iter(|| AskamaChat { page: black_box(&page) }.render().expect("renders")));
    group.bench_function("sailfish (compiled)", |b| {
        b.iter(|| SailfishChat { page: black_box(&page) }.render_once().expect("renders"));
    });
    group.finish();

    let mut group = c.benchmark_group("parse");
    group.bench_function("stencil", |b| b.iter(|| stencil.parse("chat", black_box(STENCIL)).expect("valid")));
    group.bench_function("minijinja 2", |b| {
        b.iter(|| minijinja::Environment::new().add_template_owned("chat.html", black_box(JINJA).to_owned()).expect("valid"));
    });
    group.bench_function("minijinja 3", |b| {
        b.iter(|| minijinja3::Environment::new().add_template_owned("chat.html", black_box(JINJA).to_owned()).expect("valid"));
    });
    group.bench_function("tera", |b| b.iter(|| tera::Tera::default().add_raw_template("chat.html", black_box(TERA)).expect("valid")));
    group.bench_function("handlebars", |b| {
        b.iter(|| handlebars::Template::compile(black_box(HANDLEBARS)).expect("valid"));
    });
    group.finish();
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
