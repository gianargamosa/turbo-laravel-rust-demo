use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Map, Value as Json, json};
use stencil::{Environment, Error, Loader, Options, Template};

struct Views {
    environment: Environment,
    sources: HashMap<&'static str, &'static str>,
}

impl Views {
    fn new(sources: &[(&'static str, &'static str)]) -> Self {
        Self {
            environment: Environment::new(),
            sources: sources.iter().copied().collect(),
        }
    }

    fn render(&self, name: &str, data: Json) -> Result<String, Error> {
        self.render_block(name, None, data)
    }

    fn render_block(&self, name: &str, block: Option<&str>, data: Json) -> Result<String, Error> {
        let template = self.load(name)?;
        let data: Map<String, Json> = serde_json::from_value(data).expect("data is an object");
        let options = Options {
            loader: Some(self),
            block,
            ..Options::default()
        };
        self.environment.render_with(&template, &[&data], options)
    }
}

impl Loader for Views {
    fn load(&self, name: &str) -> Result<Arc<Template>, Error> {
        let source = self
            .sources
            .get(name)
            .ok_or_else(|| Error::new(format!("there's no view `{name}`"), name))?;
        self.environment.parse(name, source).map(Arc::new)
    }
}

fn located(error: &Error) -> String {
    format!(
        "{} line {}: {}",
        error.template(),
        error.line().unwrap_or_default(),
        error.message()
    )
}

#[test]
fn layouts_fill_blocks_from_the_most_derived_template() {
    let views = Views::new(&[
        (
            "app",
            "<title>@block ('title'){{ app }}@endblock</title>\n<main>\n@block ('content')\n@endblock\n</main>",
        ),
        (
            "shell",
            "@extends ('app')\n@block ('content')\n<nav></nav>\n@block ('main')\n@endblock\n@endblock\n",
        ),
        (
            "page",
            "@extends ('shell')\n@block ('title')Page - @parent@endblock\n@block ('main')\n<p>{{ text }}</p>\n@endblock\n",
        ),
    ]);

    assert_eq!(
        views
            .render("page", json!({ "app": "Synopsis", "text": "Hi" }))
            .unwrap(),
        "<title>Page - Synopsis</title>\n<main>\n<nav></nav>\n<p>Hi</p>\n</main>"
    );
    assert_eq!(
        views
            .render_block("page", Some("main"), json!({ "text": "Hi" }))
            .unwrap(),
        "<p>Hi</p>\n"
    );
}

#[test]
fn includes_see_locals_and_take_extra_data() {
    let views = Views::new(&[
        (
            "list",
            "@let suffix = '!'\n@for (item of items)\n@include ('item', { index: loop.index })\n@endfor",
        ),
        ("item", "<li>{{ index }}: {{ item }}{{ suffix }} {{ title }}</li>\n"),
    ]);

    assert_eq!(
        views
            .render("list", json!({ "items": ["a", "b"], "title": "T" }))
            .unwrap(),
        "<li>0: a! T</li>\n<li>1: b! T</li>\n"
    );
}

#[test]
fn components_take_attributes_and_a_slot() {
    let views = Views::new(&[
        (
            "page",
            r#"<x-card title="Hi {{ name }}" :count="2 + 1" open data-id="7"><b>{{ name }}</b></x-card>|<x-card title="Empty" />"#,
        ),
        (
            "components.card",
            r"<section{{ attrs(attributes, 'title', 'count') }}><h2>{{ title }} {{ count }}</h2>{{ slot }}</section>",
        ),
    ]);

    assert_eq!(
        views.render("page", json!({ "name": "<Ann>" })).unwrap(),
        r#"<section open data-id="7"><h2>Hi &lt;Ann&gt; 3</h2><b>&lt;Ann&gt;</b></section>|<section><h2>Empty </h2></section>"#
    );
}

#[test]
fn reports_errors_in_the_template_they_happen_in() {
    let views = Views::new(&[
        ("page", "line one\n@include ('broken')"),
        ("broken", "ok\n{{ items < 1 }}"),
        ("missing", "\n@include ('nowhere')"),
        ("looping", "@include ('looping')"),
        ("child", "@extends ('page')\n<p>outside</p>"),
    ]);

    let error = views.render("page", json!({ "items": [] })).unwrap_err();
    assert_eq!(located(&error), "broken line 2: can't compare a list with a number");

    let error = views.render("missing", json!({})).unwrap_err();
    assert_eq!(located(&error), "missing line 2: there's no view `nowhere` (nowhere)");

    let error = views.render("looping", json!({})).unwrap_err();
    assert!(error.message().contains("nested too deeply"), "{error}");

    let error = views.load("child").unwrap_err();
    assert_eq!(
        located(&error),
        "child line 2: a template that `@extends` another can only hold `@block`s outside them"
    );
}

#[test]
fn slices_strings_and_lists() {
    let views = Views::new(&[("page", "{{ name.slice(0, 1) }} {{ items.slice(-2) | join:',' }}")]);
    assert_eq!(
        views
            .render("page", json!({ "name": "Ann", "items": [1, 2, 3] }))
            .unwrap(),
        "A 2,3"
    );
}
