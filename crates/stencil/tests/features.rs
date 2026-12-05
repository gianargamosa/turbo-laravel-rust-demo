//! The directives and pipes beyond the basics: loop control, stacks, once, named slots, props,
//! verbatim text, whitespace control, script-safe JSON, formatting, and limits.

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
        let template = self.load(name)?;
        let data: Map<String, Json> = serde_json::from_value(data).expect("data is an object");
        let options = Options {
            loader: Some(self),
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

fn render(source: &'static str, data: Json) -> String {
    Views::new(&[("page", source)])
        .render("page", data)
        .unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn loops_break_and_continue() {
    let data = json!({ "items": [1, 2, 3, 4, 5] });
    assert_eq!(
        render("@for (n of items)@if (n == 4)@break@endif{{ n }}@endfor", data.clone()),
        "123"
    );
    assert_eq!(
        render("@for (n of items)@continue (n % 2 == 0){{ n }}@endfor", data.clone()),
        "135"
    );
    assert_eq!(
        render("@for (n of items)@break (n > 2){{ n }}@endfor", data.clone()),
        "12"
    );
    // A `@break` stops the innermost loop only.
    assert_eq!(
        render(
            "@for (a of [1, 2])@for (b of items)@break (b > 2){{ a }}{{ b }} @endfor@endfor",
            data
        ),
        "11 12 21 22 "
    );
}

#[test]
fn unless_is_if_not() {
    assert_eq!(
        render("@unless (done)open @else done @endunless", json!({ "done": false })),
        "open "
    );
    assert_eq!(
        render("@unless (done)open @else done @endunless", json!({ "done": true })),
        " done "
    );
}

#[test]
fn loop_numbers_count_from_one() {
    assert_eq!(
        render(
            "@for (x of items){{ loop.number }}/{{ loop.count }} {{ loop.remaining }} @endfor",
            json!({ "items": ["a", "b", "c"] })
        ),
        "1/3 2 2/3 1 3/3 0 "
    );
}

#[test]
fn pushes_reach_stacks_anywhere_on_the_page() {
    let views = Views::new(&[
        (
            "layout",
            "<head>@stack ('head')</head>\n<body>@block ('body')@endblock</body>",
        ),
        (
            "page",
            "@extends ('layout')\n@block ('body')\n@push ('head')<script src=\"a.js\"></script>@endpush\n<p>Hi</p>@include ('part')\n@endblock",
        ),
        ("part", "@push ('head')<link rel=\"b\">@endpush<i>part</i>"),
    ]);
    assert_eq!(
        views.render("page", json!({})).unwrap(),
        "<head><script src=\"a.js\"></script><link rel=\"b\"></head>\n<body>\n<p>Hi</p><i>part</i>\n</body>"
    );
    assert_eq!(
        render("[@stack ('nothing')]", json!({})),
        "[]",
        "an empty stack renders nothing"
    );
}

#[test]
fn components_take_named_slots() {
    let views = Views::new(&[
        (
            "page",
            "<x-card><x-slot:title><b>{{ name }}</b></x-slot:title>Body<x-slot name=\"footer\">Foot</x-slot></x-card>",
        ),
        (
            "components.card",
            "<h2>{{ title }}</h2><p>{{ slot }}</p>@if (footer)<footer>{{ footer }}</footer>@endif",
        ),
    ]);
    assert_eq!(
        views.render("page", json!({ "name": "<Ann>" })).unwrap(),
        "<h2><b>&lt;Ann&gt;</b></h2><p>Body</p><footer>Foot</footer>"
    );

    let error = Views::new(&[("page", "<x-card><x-slot:a>1</x-slot:a><x-slot:a>2</x-slot:a></x-card>")])
        .load("page")
        .unwrap_err();
    assert_eq!(error.message(), "`<x-card>` already has a slot named `a`");
}

#[test]
fn dashes_trim_whitespace_around_values() {
    assert_eq!(
        render("<p>\n    {{- name -}}\n</p>", json!({ "name": "Ann" })),
        "<p>Ann</p>"
    );
    assert_eq!(render("a {{- 'b' }} c", json!({})), "ab c");
    assert_eq!(render("a {{ 'b' -}} c", json!({})), "a bc");
    // A minus sign right after `{{` is still a negative number.
    assert_eq!(render("{{ -1 }} {{ 3 - 1 }}", json!({})), "-1 2");
}

#[test]
fn json_is_safe_inside_scripts_and_attributes() {
    let data = json!({ "user": { "name": "</script><script>alert('x')</script> & co" } });
    assert_eq!(
        render("<script>const user = {{ user | json }};</script>", data.clone()),
        r#"<script>const user = {"name":"\u003c/script\u003e\u003cscript\u003ealert(\u0027x\u0027)\u003c/script\u003e \u0026 co"};</script>"#
    );
    assert_eq!(
        render(
            r#"<div data-user="{{ user | json }}" title="a {{ user | json }}"></div>"#,
            json!({ "user": { "a": 1 } })
        ),
        r#"<div data-user="{&quot;a&quot;:1}" title="a {&quot;a&quot;:1}"></div>"#
    );
}

#[test]
fn safe_markup_is_still_escaped_inside_attributes() {
    assert_eq!(
        render(
            r#"<p title="{{ html | raw }}" data-x="x {{ html | raw }}">{{ html | raw }}</p>"#,
            json!({ "html": "\"><b>" })
        ),
        r#"<p title="&quot;&gt;&lt;b&gt;" data-x="x &quot;&gt;&lt;b&gt;">"><b></p>"#
    );
}

#[test]
fn formats_text_numbers_sizes_and_dates() {
    assert_eq!(
        render(
            "{{ 'Hello there, friend' | truncate:11 }}|{{ 'short' | truncate:11 }}|{{ 'abcdef' | truncate:4:'..' }}",
            json!({})
        ),
        "Hello there…|short|abcd.."
    );
    assert_eq!(
        render(
            "{{ 1234567.891 | number:2 }} {{ 1234 | number }} {{ -9876.5 | number:1 }} {{ 1234.5 | number:2:',':'.' }}",
            json!({})
        ),
        "1,234,567.89 1,234 -9,876.5 1.234,50"
    );
    assert_eq!(
        render(
            "{{ 512 | filesize }} {{ 2048 | filesize }} {{ 1572864 | filesize }} {{ 1073741824 | filesize }}",
            json!({})
        ),
        "512 B 2 KB 1.5 MB 1 GB"
    );
    let data = json!({
        "iso": "2026-03-07T09:05:03Z",
        "offset": "2026-12-31T23:30:00+08:00",
        "day": "2026-01-02",
        "unix": 0,
    });
    assert_eq!(
        render(
            "{{ iso | date }}|{{ iso | date:'%a %e %b %Y, %I:%M:%S %p' }}|{{ offset | date:'%B %d, %H:%M %z' }}|{{ day | date:'%A %j' }}|{{ unix | date:'%Y-%m-%d %H:%M' }}",
            data
        ),
        "2026-03-07|Sat  7 Mar 2026, 09:05:03 AM|December 31, 23:30 +0800|Friday 002|1970-01-01 00:00"
    );
    assert_eq!(render("[{{ 'not a date' | date }}]", json!({})), "[]");
}

#[test]
fn ago_describes_time_relative_to_now() {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let now = i64::try_from(now).unwrap();
    let data = json!({
        "now": now,
        "minutes": now - 5 * 60,
        "hour": now - 3600,
        "days": now - 3 * 86_400,
        "later": now + 2 * 86_400 + 60,
    });
    assert_eq!(
        render(
            "{{ now | ago }}|{{ minutes | ago }}|{{ hour | ago }}|{{ days | ago }}|{{ later | ago }}",
            data
        ),
        "just now|5 minutes ago|1 hour ago|3 days ago|in 2 days"
    );
}

#[test]
fn limits_stop_runaway_renders() {
    let environment = Environment::new();
    let template = environment
        .parse(
            "page",
            "@for (a of range(0, 1000))@for (b of range(0, 1000))........@endfor@endfor",
        )
        .unwrap();
    let data = Map::new();
    let options = Options {
        max_output: 64 * 1024,
        ..Options::default()
    };
    let error = environment.render_with(&template, &[&data], options).unwrap_err();
    assert_eq!(error.message(), "the output grew past its limit of 65536 bytes");

    let template = environment.parse("page", "{{ range(0, 100000000) | length }}").unwrap();
    let error = environment.render(&template, &[&data]).unwrap_err();
    assert!(error.message().contains("at most 1000000"), "{error}");

    let deep = format!("{{{{ {}1{} }}}}", "(".repeat(500), ")".repeat(500));
    let error = environment.parse("page", &deep).unwrap_err();
    assert!(error.message().contains("nests too deeply"), "{error}");

    let deep = "@if (a)".repeat(500);
    let error = environment.parse("page", &deep).unwrap_err();
    assert!(error.message().contains("nest more than 128 deep"), "{error}");
}

#[test]
fn prepends_go_before_pushes() {
    let views = Views::new(&[(
        "page",
        "@stack ('js')@push ('js')<a>@endpush @prepend ('js')<b>@endprepend @prepend ('js')<c>@endprepend @push ('js')<d>@endpush",
    )]);
    assert_eq!(views.render("page", json!({})).unwrap(), "<c><b><a><d>   ");
}

#[test]
fn once_renders_its_body_one_time_per_render() {
    let views = Views::new(&[
        (
            "page",
            "@stack ('js')@for (n of [1, 2])<x-chart />@endfor@for (n of [1, 2])@once[{{ n }}]@endonce@endfor",
        ),
        (
            "components.chart",
            "@once\n    @push ('js')<script src=\"chart.js\"></script>@endpush\n@endonce\n<canvas></canvas>",
        ),
    ]);
    assert_eq!(
        views.render("page", json!({})).unwrap(),
        "<script src=\"chart.js\"></script>    \n<canvas></canvas><canvas></canvas>[1]"
    );
}

#[test]
fn props_become_variables_and_the_rest_stay_attributes() {
    let views = Views::new(&[
        (
            "page",
            "<x-button kind=\"danger\" data-action=\"click->form#submit\" class=\"w-full\" disabled>Go</x-button>|<x-button>Ok</x-button>",
        ),
        (
            "components.button",
            "@props ({ kind: 'primary', type: 'button' })\n<button{{ attrs(attributes, { type: type, class: 'btn btn-' + kind }) }}>{{ slot }}</button>",
        ),
    ]);
    assert_eq!(
        views.render("page", json!({ "kind": "outer" })).unwrap(),
        "<button type=\"button\" class=\"btn btn-danger w-full\" data-action=\"click-&gt;form#submit\" disabled>Go</button>\
         |<button type=\"button\" class=\"btn btn-primary\">Ok</button>"
    );

    let views = Views::new(&[
        ("page", "<x-tag label=\"Hi\" id=\"t\" />"),
        (
            "components.tag",
            "@props (['label'])\n<b{{ attrs(attributes) }}>{{ label }}{{ id }}</b>",
        ),
    ]);
    assert_eq!(
        views.render("page", json!({})).unwrap(),
        "<b id=\"t\">Hi</b>",
        "attributes that aren't props aren't variables"
    );

    let views = Views::new(&[
        (
            "page",
            "<x-alert><x-slot:title><b>Oops</b></x-slot:title>Body</x-alert>",
        ),
        (
            "components.alert",
            "@props ({ title: null })\n<h2>{{ title }}</h2>{{ slot }}",
        ),
    ]);
    assert_eq!(
        views.render("page", json!({})).unwrap(),
        "<h2><b>Oops</b></h2>Body",
        "a named slot fills the prop of its name"
    );

    let error = Views::new(&[("page", "@if (a)\n@props (['a'])\n@endif")])
        .load("page")
        .unwrap_err();
    assert_eq!(error.message(), "`@props` goes once at the top of a component");
}

#[test]
fn attrs_merge_defaults_like_blade() {
    assert_eq!(
        render(
            "<p{{ attrs(given, { class: 'a', style: 'color: red;', id: 'x', title: 'T' }, 'title') }}>",
            json!({ "given": { "class": "b", "style": "margin: 0", "id": "y", "hidden": true } })
        ),
        "<p class=\"a b\" style=\"color: red; margin: 0\" id=\"y\" hidden>"
    );
    assert_eq!(
        render(
            "<p style=\"{{ styles('color: red;', { 'font-weight: bold': strong, 'display: none': hidden }) }}\">",
            json!({ "strong": true, "hidden": false })
        ),
        "<p style=\"color: red; font-weight: bold\">"
    );
}

#[test]
fn verbatim_keeps_text_as_it_is() {
    assert_eq!(
        render(
            "<div>\n    @verbatim\n    {{ name }} @if (x) <x-card /> {{-- no --}}\n    @endverbatim\n</div>{{ name }}",
            json!({ "name": "Ann" })
        ),
        "<div>\n    {{ name }} @if (x) <x-card /> {{-- no --}}\n</div>Ann"
    );
    let error = Views::new(&[("page", "@verbatim {{ a }}")]).load("page").unwrap_err();
    assert_eq!(error.message(), "`@verbatim` is never closed with `@endverbatim`");
}
