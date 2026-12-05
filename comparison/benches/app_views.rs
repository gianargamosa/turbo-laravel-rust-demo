//! The app's real chat page, `chats.show`: a layout two deep, includes for every sidebar chat
//! and message, Turbo frames, and the composer. Stencil renders the app's current views, and
//! MiniJinja the Jinja views they replaced (`templates/app-jinja`), with the same stand-in
//! helpers, so the engines are what differ.

use std::collections::HashMap;
use std::hint::black_box;
use std::path::Path;
use std::sync::Arc;

use criterion::{Criterion, criterion_group, criterion_main};
use serde_json::{Map, Value as Json, json};

const STENCIL_VIEWS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../resources/views");
const JINJA_VIEWS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/templates/app-jinja");

fn icon(name: &str, class: &str) -> String {
    format!(r#"<svg class="{class} lucide lucide-{name}" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14"/></svg>"#)
}

fn route(name: &str, ids: &[String]) -> String {
    let mut url = format!("http://localhost:8000/{}", name.replace("::", "/"));
    for id in ids {
        url.push('/');
        url.push_str(id);
    }
    url
}

const CSRF_FIELD: &str = r#"<input type="hidden" name="_token" value="kDTSlP0zBqXbM2oFuA4wGrdCe7HyYn1Vj8NIxQvs">"#;
const VITE: &str = r#"<link rel="stylesheet" href="/build/assets/app.css"><script type="module" src="/build/assets/app.js"></script>"#;

fn data() -> Map<String, Json> {
    let chats: Vec<Json> = (1..=20)
        .map(|id| json!({ "id": id, "title": format!("Chat about topic {id}"), "channel_id": if id % 5 == 0 { json!(3) } else { json!(null) } }))
        .collect();
    let mut messages = Vec::new();
    for turn in 0..4 {
        messages.push(json!({
            "id": turn * 2 + 1,
            "role": "user",
            "status": "done",
            "content": format!("What changed in release {turn}? Tell me what's new."),
            "attachments": if turn == 0 {
                json!([
                    { "id": 1, "name": "notes.pdf", "mime_type": "application/pdf" },
                    { "id": 2, "name": "screen.png", "mime_type": "image/png" },
                ])
            } else {
                json!([])
            },
            "citations": [],
        }));
        messages.push(json!({
            "id": turn * 2 + 2,
            "role": "assistant",
            "status": "done",
            "content": "**Two** posts mention it.\n\n- The first <one>\n- The second",
            "attachments": [],
            "citations": [
                { "url": "https://example.com/a", "title": "Release notes" },
                { "url": "https://example.com/b", "title": null },
            ],
        }));
    }
    let providers = json!([
        { "provider": "anthropic", "label": "Anthropic", "model": "claude-sonnet", "logo": "claude", "available": true, "web": true },
        { "provider": "openai", "label": "OpenAI", "model": "gpt", "logo": "openai", "available": true, "web": true },
        { "provider": "gemini", "label": "Gemini", "model": "gemini-pro", "logo": "gemini", "available": false, "web": true },
        { "provider": "deepseek", "label": "DeepSeek", "model": "deepseek-flash", "logo": "deepseek", "available": true, "web": false },
    ]);

    let Json::Object(map) = json!({
        "app_name": "Synopsis",
        "locale": "en",
        "turbo_frame": null,
        "user": { "id": 1, "name": "Grace Hopper", "email": "grace@example.com" },
        "chat": { "id": 7, "title": "It's a chat", "web": true, "channel_id": null },
        "chats": chats,
        "messages": messages,
        "starters": ["What's new this week?", "Summarize the refund policy"],
        "channel": null,
        "provider": "anthropic",
        "providers": providers,
    }) else {
        unreachable!()
    };
    map
}

// Stencil

struct Views(HashMap<String, Arc<stencil::Template>>);

impl stencil::Loader for Views {
    fn load(&self, name: &str) -> Result<Arc<stencil::Template>, stencil::Error> {
        self.0.get(name).cloned().ok_or_else(|| stencil::Error::new("no such view", name))
    }
}

fn view_sources(root: &Path) -> Vec<(String, String)> {
    let mut sources = Vec::new();
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory).expect("views") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                directories.push(path);
            } else if path.extension().is_some_and(|extension| extension == "html") {
                let name = path.strip_prefix(root).unwrap().with_extension("");
                let name = name.to_string_lossy().replace('/', ".");
                sources.push((name, std::fs::read_to_string(&path).expect("view")));
            }
        }
    }
    sources
}

fn stencil_environment() -> stencil::Environment {
    use stencil::Value;

    fn option<'a>(args: &[Value<'a>], index: usize, key: &str) -> Option<String> {
        match args.get(index)?.as_json()? {
            Json::Object(options) => options.get(key)?.as_str().map(str::to_owned),
            _ => None,
        }
    }
    fn id(value: &Value<'_>) -> String {
        match value.as_json() {
            Some(Json::Object(record)) => record.get("id").map(ToString::to_string).unwrap_or_default(),
            Some(Json::String(text)) => text.clone(),
            Some(other) => other.to_string(),
            None => value.as_str().map(str::to_owned).unwrap_or_default(),
        }
    }

    let mut environment = stencil::Environment::new();
    environment
        .add_function("t", |args| Ok(args[0].clone()))
        .add_function("icon", |args| {
            let class = option(args, 1, "class").unwrap_or_default();
            Ok(Value::safe(icon(args[0].as_str().unwrap_or_default(), &class)))
        })
        .add_function("logo", |args| {
            let class = option(args, 1, "class").unwrap_or_default();
            Ok(Value::safe(icon(args[0].as_str().unwrap_or_default(), &class)))
        })
        .add_function("markdown", |args| Ok(Value::safe(args[0].as_str().unwrap_or_default().to_owned())))
        .add_function("route", |args| {
            let ids: Vec<String> = args[1..].iter().map(id).collect();
            Ok(Value::from(route(args[0].as_str().unwrap_or_default(), &ids)))
        })
        .add_function("vite", |_| Ok(Value::safe(VITE)))
        .add_function("csrf_field", |_| Ok(Value::safe(CSRF_FIELD)))
        .add_function("csrf_token", |_| Ok(Value::from("kDTSlP0zBqXbM2oFuA4wGrdCe7HyYn1Vj8NIxQvs")))
        .add_function("session", |_| Ok(Value::Null))
        .add_function("error", |_| Ok(Value::Null))
        .add_function("old", |args| Ok(args.get(1).cloned().unwrap_or(Value::Null)))
        .add_function("dom_id", |args| {
            let prefix = args[0].as_str().unwrap_or_default();
            Ok(Value::from(format!("{prefix}_{}", id(&args[1]))))
        });
    environment
}

// MiniJinja

#[derive(Debug)]
struct Attributes(minijinja::Value);

impl minijinja::value::Object for Attributes {
    fn call_method(
        self: &Arc<Self>,
        _state: &minijinja::State<'_, '_>,
        method: &str,
        args: &[minijinja::Value],
    ) -> Result<minijinja::Value, minijinja::Error> {
        use minijinja::value::Kwargs;
        if method != "merge" {
            return Err(minijinja::Error::from(minijinja::ErrorKind::UnknownMethod));
        }
        let mut html = String::new();
        let mut write = |name: &str, value: &minijinja::Value| {
            if value.is_none() || value.is_undefined() || *value == minijinja::Value::from(false) {
                return;
            }
            html.push(' ');
            html.push_str(name);
            if *value != minijinja::Value::from(true) {
                html.push_str("=\"");
                html.push_str(&minijinja::HtmlEscape(&value.to_string()).to_string());
                html.push('"');
            }
        };
        let (kwargs,): (Kwargs,) = minijinja::value::from_args(args)?;
        for name in kwargs.args() {
            write(name, &kwargs.peek::<minijinja::Value>(name)?);
        }
        if let Ok(keys) = self.0.try_iter() {
            for key in keys {
                write(&key.to_string(), &self.0.get_item(&key)?);
            }
        }
        Ok(minijinja::Value::from_safe_string(html.trim_start().to_owned()))
    }
}

fn minijinja_environment() -> minijinja::Environment<'static> {
    use minijinja::value::{Kwargs, Rest, Value};

    fn id(value: &Value) -> String {
        match value.get_attr("id") {
            Ok(id) if !id.is_undefined() => id.to_string(),
            _ => value.to_string(),
        }
    }

    let mut environment = minijinja::Environment::new();
    environment.set_auto_escape_callback(|_| minijinja::AutoEscape::Html);
    for (name, source) in view_sources(Path::new(JINJA_VIEWS)) {
        let name = if name == "turbo-macros" { "turbo::macros".to_owned() } else { name };
        environment.add_template_owned(name, source).expect("valid");
    }
    environment.add_function("t", |key: Value, _: Kwargs| key);
    environment.add_filter("t", |key: Value| key);
    environment.add_function("icon", |name: &str, kwargs: Kwargs| -> Result<Value, minijinja::Error> {
        let class: Option<&str> = kwargs.get("class")?;
        Ok(Value::from_safe_string(icon(name, class.unwrap_or_default())))
    });
    environment.add_function("logo", |name: &str, kwargs: Kwargs| -> Result<Value, minijinja::Error> {
        let class: Option<&str> = kwargs.get("class")?;
        Ok(Value::from_safe_string(icon(name, class.unwrap_or_default())))
    });
    environment.add_filter("markdown", |text: &str| Value::from_safe_string(text.to_owned()));
    environment.add_function("route", |name: &str, params: Rest<Value>| {
        let ids: Vec<String> = params.iter().map(id).collect();
        route(name, &ids)
    });
    environment.add_function("vite", |_: Value| Value::from_safe_string(VITE.to_owned()));
    environment.add_function("csrf_field", || Value::from_safe_string(CSRF_FIELD.to_owned()));
    environment.add_function("csrf_token", || "kDTSlP0zBqXbM2oFuA4wGrdCe7HyYn1Vj8NIxQvs");
    environment.add_function("session", |_: &str| Value::from(()));
    environment.add_function("error", |_: &str, _: Kwargs| Value::from(()));
    environment.add_function("old", |_: &str, default: Value| default);
    environment.add_function("dom_id", |prefix: &str, record: Value| format!("{prefix}_{}", id(&record)));
    environment.add_function("attributes", |attrs: Value| Value::from_object(Attributes(attrs)));
    environment
}

fn benchmark(c: &mut Criterion) {
    let data = data();

    let stencil = stencil_environment();
    let sources = view_sources(Path::new(STENCIL_VIEWS));
    let views = Views(
        sources
            .iter()
            .map(|(name, source)| (name.clone(), Arc::new(stencil.parse(name, source).expect("valid"))))
            .collect(),
    );
    let page = views.0["chats.show"].clone();
    let options = stencil::Options { loader: Some(&views), ..stencil::Options::default() };
    let stencil_html = stencil.render_with(&page, &[&data], options).expect("renders");

    let jinja = minijinja_environment();
    let jinja_page = jinja.get_template("chats.show").expect("template");
    let jinja_data = minijinja::Value::from_serialize(&data);
    let jinja_html = jinja_page.render(&jinja_data).expect("renders");

    if let Ok(directory) = std::env::var("DUMP") {
        std::fs::write(format!("{directory}/stencil.html"), &stencil_html).unwrap();
        std::fs::write(format!("{directory}/jinja.html"), &jinja_html).unwrap();
    }
    let words = |html: &str| html.split_whitespace().collect::<Vec<_>>().join(" ");
    eprintln!(
        "chats.show: stencil {} bytes, minijinja {} bytes ({} and {} without whitespace)",
        stencil_html.len(),
        jinja_html.len(),
        words(&stencil_html).len(),
        words(&jinja_html).len()
    );

    let mut group = c.benchmark_group("chats.show render");
    group.bench_function("stencil", |b| {
        b.iter(|| stencil.render_with(&page, &[black_box(&data)], options).expect("renders"));
    });
    group.bench_function("minijinja 2", |b| b.iter(|| jinja_page.render(black_box(&jinja_data)).expect("renders")));
    group.bench_function("minijinja 2, from serde data", |b| {
        b.iter(|| jinja_page.render(black_box(&data)).expect("renders"));
    });
    group.finish();

    // Only the views the page uses, as on the Jinja side.
    let used = [
        "layouts.app", "layouts.shell", "layouts._flash", "layouts._confirm", "layouts._header", "chats.show",
        "chats._message", "chats._form", "chats._sidebar_chat", "chats._citation", "channels._platform",
        "components.turbo.frame", "components.turbo.stream-from",
    ];
    let stencil_page_sources: Vec<&(String, String)> =
        sources.iter().filter(|(name, _)| used.contains(&name.as_str())).collect();
    let jinja_sources = view_sources(Path::new(JINJA_VIEWS));
    let mut group = c.benchmark_group(format!("parse the page's views ({} stencil, {} jinja)", stencil_page_sources.len(), jinja_sources.len()));
    group.bench_function("stencil", |b| {
        b.iter(|| {
            for (name, source) in &stencil_page_sources {
                black_box(stencil.parse(name, black_box(source)).expect("valid"));
            }
        });
    });
    group.bench_function("minijinja 2", |b| {
        b.iter(|| {
            let mut environment = minijinja::Environment::new();
            for (name, source) in &jinja_sources {
                environment.add_template_owned(name.clone(), black_box(source.clone())).expect("valid");
            }
            black_box(environment);
        });
    });
    group.finish();
}

criterion_group!(benches, benchmark);
criterion_main!(benches);
