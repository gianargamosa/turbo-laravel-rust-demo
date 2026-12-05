//! Throws generated templates at the parser and renderer: neither may panic, whatever the input.
//! Templates are stitched from pieces of the syntax, then mutated byte by byte, so they get
//! deep into the parser rather than failing on the first character.
//!
//! `cargo test --release --test fuzz` runs a quick pass; set `STENCIL_FUZZ_CASES` to run more,
//! and `STENCIL_FUZZ_SEED` to replay a run.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use serde_json::{Map, Value as Json, json};
use stencil::{Environment, Error, Loader, Options, Template};

const PIECES: &[&str] = &[
    "{{ ",
    " }}",
    "{{- ",
    " -}}",
    "{{-- ",
    " --}}",
    "{{ name }}",
    "{{ items | length }}",
    "{{ user.name | upper }}",
    "{{ a ? b : c }}",
    "{{ a ?? 'x' }}",
    "{{ -1 }}",
    "{{ [1, 2][0] }}",
    "{{ { a: 1 }.a }}",
    "{{ n | number:2 }}",
    "{{ when | date:'%Y %B %e' }}",
    "{{ when | ago }}",
    "{{ text | truncate:3 }}",
    "{{ html | raw }}",
    "{{ user | json }}",
    "{{ range(0, 3) | join:',' }}",
    "{{ items.slice(1) }}",
    "{{ name.startsWith('A') }}",
    "@if (",
    "@if (a)",
    "@elseif (b)",
    "@else",
    "@endif",
    "@unless (a)",
    "@endunless",
    "@for (x of items)",
    "@for (k, v of user)",
    "@empty",
    "@endfor",
    "@break",
    "@continue (x)",
    "@switch (n)",
    "@case (1, 2)",
    "@default",
    "@endswitch",
    "@let x = 1",
    "@let",
    "@block ('main')",
    "@endblock",
    "@parent",
    "@extends ('base')",
    "@include ('part')",
    "@include ('part', { x: 1 })",
    "@push ('head')",
    "@endpush",
    "@stack ('head')",
    "@@",
    "@{{",
    "<x-card>",
    "</x-card>",
    "<x-card title=\"t {{ name }}\" :n=\"1 + 1\" open />",
    "<x-slot:title>",
    "</x-slot:title>",
    "<x-slot name=\"foot\">",
    "</x-slot>",
    "<p class=\"",
    "\">",
    "<a href=\"{{ url }}\">",
    "<input disabled=\"{{ off }}\">",
    "<script>",
    "</script>",
    "<style>",
    "</style>",
    "'",
    "\"",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "|",
    ":",
    "?",
    "!",
    "-",
    "<",
    ">",
    "/",
    "\n",
    "  ",
    "@",
    "é",
    "日本",
    "\u{F0001}",
    "x",
    "1",
];

/// xorshift64*, so a run can be replayed from its seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }
}

fn template(rng: &mut Rng) -> String {
    let mut text = String::new();
    for _ in 0..rng.below(24) {
        text.push_str(PIECES[rng.below(PIECES.len())]);
    }
    for _ in 0..rng.below(4) {
        let mut at = rng.below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        match rng.below(3) {
            0 => text.insert(at, char::from(b" {}@()<>\"'-:|"[rng.below(13)])),
            1 if at < text.len() => {
                let end = (at + 1..=text.len()).find(|end| text.is_char_boundary(*end)).unwrap();
                text.replace_range(at..end, "");
            }
            _ => text.truncate(at),
        }
    }
    text
}

struct Views {
    environment: Environment,
    sources: HashMap<&'static str, String>,
}

impl Loader for Views {
    fn load(&self, name: &str) -> Result<Arc<Template>, Error> {
        let source = self.sources.get(name).ok_or_else(|| Error::new("missing", name))?;
        self.environment.parse(name, source).map(Arc::new)
    }
}

fn case(rng: &mut Rng, data: &Map<String, Json>) -> Result<(), String> {
    let sources: HashMap<&'static str, String> = [
        ("page", template(rng)),
        ("base", template(rng)),
        ("part", template(rng)),
        ("components.card", template(rng)),
    ]
    .into_iter()
    .collect();
    let views = Views {
        environment: Environment::new(),
        sources,
    };

    let outcome = catch_unwind(AssertUnwindSafe(|| {
        if let Ok(page) = views.load("page") {
            let options = Options {
                loader: Some(&views),
                max_output: 1 << 20,
                ..Options::default()
            };
            let _ = views.environment.render_with(&page, &[data], options);
            let _ = views.environment.render_text(&page, &[data]);
        }
    }));
    outcome.map_err(|_| format!("{:#?}", views.sources))
}

#[test]
fn nothing_panics() {
    let cases: u64 = std::env::var("STENCIL_FUZZ_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(20_000);
    let seed: u64 = std::env::var("STENCIL_FUZZ_SEED")
        .ok()
        .and_then(|seed| seed.parse().ok())
        .unwrap_or(0x5eed_cafe);
    let Json::Object(data) = json!({
        "name": "Ann", "a": true, "b": 0, "c": "c", "n": 1234.5, "x": 2, "off": false, "url": "/a?b=c",
        "when": "2026-03-07T09:05:03+08:00", "text": "Hello there", "html": "<b>hi</b>",
        "items": [1, "two", { "three": 3 }, null, [5]], "user": { "name": "<Ann>", "age": 3 },
    }) else {
        unreachable!()
    };

    static PANIC: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(|info| {
        *PANIC.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = info.to_string();
    }));
    let mut rng = Rng(seed);
    let mut failure = None;
    for _ in 0..cases {
        if let Err(sources) = case(&mut rng, &data) {
            failure = Some(sources);
            break;
        }
    }
    std::panic::set_hook(report);

    if let Some(sources) = failure {
        let message = PANIC.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        panic!("a generated template panicked: {message}\nIts views were:\n{sources}");
    }
}
