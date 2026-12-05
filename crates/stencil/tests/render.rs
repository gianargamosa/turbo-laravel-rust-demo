use serde_json::{Map, Value as Json, json};
use stencil::{Environment, Value};

fn render_in(environment: &Environment, source: &str, data: Json) -> String {
    let template = environment
        .parse("test", source)
        .unwrap_or_else(|error| panic!("{error}"));
    let data: Map<String, Json> = serde_json::from_value(data).expect("data is an object");
    environment
        .render(&template, &[&data])
        .unwrap_or_else(|error| panic!("{error}"))
}

fn render(source: &str, data: Json) -> String {
    render_in(&Environment::new(), source, data)
}

fn parse_error(source: &str) -> String {
    let error = Environment::new()
        .parse("test", source)
        .expect_err("the template should fail");
    format!("line {}: {}", error.line().unwrap_or_default(), error.message())
}

#[test]
fn prints_values_escaped() {
    assert_eq!(
        render("<p>{{ name }}</p>", json!({ "name": "<Tom & Jerry>" })),
        "<p>&lt;Tom &amp; Jerry&gt;</p>"
    );
    assert_eq!(
        render(
            "{{ count }} {{ ok }} [{{ missing }}]",
            json!({ "count": 3, "ok": true })
        ),
        "3 true []"
    );
    assert_eq!(render("{{ html | raw }}", json!({ "html": "<b>hi</b>" })), "<b>hi</b>");
}

#[test]
fn reads_members_indexes_and_missing_values_as_null() {
    let data = json!({ "user": { "name": "Ada", "tags": ["a", "b"] }, "key": "name" });
    assert_eq!(
        render("{{ user.name }} {{ user['name'] }} {{ user[key] }}", data.clone()),
        "Ada Ada Ada"
    );
    assert_eq!(render("{{ user.tags[1] }} {{ user.tags.length }}", data.clone()), "b 2");
    assert_eq!(
        render("[{{ user.missing.deeper }}] [{{ nobody?.name }}]", data),
        "[] []"
    );
}

#[test]
fn evaluates_operators() {
    let data = json!({ "a": 7, "b": 2, "name": "Ada", "none": null, "empty": [] });
    assert_eq!(
        render(
            "{{ a + b }} {{ a - b }} {{ a * b }} {{ a / b }} {{ a % b }} {{ 8 / 2 }}",
            data.clone()
        ),
        "9 5 14 3.5 1 4"
    );
    assert_eq!(
        render(
            "{{ a > b && b >= 2 }} {{ a == 7 }} {{ a === 7 }} {{ a != 7 }} {{ !empty }}",
            data.clone()
        ),
        "true true true false true"
    );
    assert_eq!(
        render(
            "{{ none ?? 'fallback' }} {{ name || 'x' }} {{ none && 'x' }}",
            data.clone()
        ),
        "fallback Ada "
    );
    assert_eq!(
        render("{{ a > 5 ? 'big' : 'small' }} {{ 'Hi ' + name }} {{ -a }}", data),
        "big Hi Ada -7"
    );
}

#[test]
fn calls_methods_and_pipes() {
    let data = json!({ "mime": "image/png", "tags": ["x", "y"], "n": 4.56789 });
    assert_eq!(
        render(
            "{{ mime.startsWith('image/') }} {{ tags.includes('y') }} {{ mime.endsWith('.gif') }}",
            data.clone()
        ),
        "true true false"
    );
    assert_eq!(
        render(
            "{{ tags | join:', ' }} {{ mime | upper }} {{ n | round:2 }} {{ tags | first }}",
            data.clone()
        ),
        "x, y IMAGE/PNG 4.57 x"
    );
    assert_eq!(render("{{ tags | json }}", data), r#"["x","y"]"#);
}

#[test]
fn reads_expressions_that_only_look_simple() {
    let data = json!({ "a": { "b": 1 }, "items": ["x", "y"], "of": [1] });
    assert_eq!(
        render(r#"{{ 'a' + 'b' }} {{ 'it\'s' }} {{ "say 'hi'" }}"#, data.clone()),
        "ab it&#039;s say &#039;hi&#039;"
    );
    assert_eq!(render("{{ a.b }} {{ true }} {{ a.b.c }}", data.clone()), "1 true ");
    assert_eq!(render("@for (n of [1, 2]){{ n }} @endfor", data.clone()), "1 2 ");
    assert_eq!(
        render("@for (i, item of items){{ i }}{{ item }}@endfor", data.clone()),
        "0x1y"
    );
    assert_eq!(render("@for (x of of){{ x }}@endfor", data), "1");
    assert_eq!(parse_error("{{ a..b }}"), "line 1: expected a name but found `.`");
}

#[test]
fn branches_with_if_elseif_and_else() {
    let source = "@if (n > 10)\n  big\n@elseif (n > 5)\n  medium\n@else if (n > 0)\n  small\n@else\n  none\n@endif\n";
    assert_eq!(render(source, json!({ "n": 20 })), "  big\n");
    assert_eq!(render(source, json!({ "n": 7 })), "  medium\n");
    assert_eq!(render(source, json!({ "n": 1 })), "  small\n");
    assert_eq!(render(source, json!({ "n": 0 })), "  none\n");
    assert_eq!(
        render("<b>@if (on) yes @else no @endif</b>", json!({ "on": true })),
        "<b> yes </b>"
    );
}

#[test]
fn loops_with_the_loop_variable_and_empty() {
    let source = "<ul>\n  @for (item of items)\n    <li>{{ loop.index }}:{{ item }}@if (loop.last)!@endif</li>\n  @empty\n    <li>none</li>\n  @endfor\n</ul>";
    assert_eq!(
        render(source, json!({ "items": ["a", "b"] })),
        "<ul>\n    <li>0:a</li>\n    <li>1:b!</li>\n</ul>"
    );
    assert_eq!(render(source, json!({ "items": [] })), "<ul>\n    <li>none</li>\n</ul>");
    assert_eq!(render(source, json!({})), "<ul>\n    <li>none</li>\n</ul>");
}

#[test]
fn loops_over_keys_and_nested_loops() {
    assert_eq!(
        render(
            "@for (key, value of map){{ key }}={{ value }};@endfor",
            json!({ "map": { "a": 1, "b": 2 } })
        ),
        "a=1;b=2;"
    );
    assert_eq!(
        render(
            "@for (i, x of list){{ i }}{{ x }}@endfor",
            json!({ "list": ["a", "b"] })
        ),
        "0a1b"
    );
    let nested = "@for (row of rows)@for (cell of row){{ cell }}@endfor|@endfor";
    assert_eq!(render(nested, json!({ "rows": [[1, 2], [3]] })), "12|3|");
}

#[test]
fn switches_on_a_value() {
    let source = "@switch (status)\n  @case ('pending', 'streaming')\n    wait\n  @case ('failed')\n    failed\n  @default\n    done\n@endswitch\n";
    assert_eq!(render(source, json!({ "status": "streaming" })), "    wait\n");
    assert_eq!(render(source, json!({ "status": "failed" })), "    failed\n");
    assert_eq!(render(source, json!({ "status": "complete" })), "    done\n");
}

#[test]
fn lets_are_scoped_to_their_block() {
    let source =
        "@let greeting = 'Hi ' + name\n{{ greeting }}\n@if (true)\n@let inner = 1\n{{ inner }}\n@endif\n[{{ inner }}]";
    assert_eq!(render(source, json!({ "name": "Ada" })), "Hi Ada\n1\n[]");
    assert_eq!(render("@let x = 1\n@let x = x + 1\n{{ x }}", json!({})), "2");
}

#[test]
fn builds_arrays_and_objects() {
    let data = json!({ "kind": "pdf", "on": true });
    assert_eq!(render("{{ { pdf: 'PDF', csv: 'CSV' }[kind] }}", data.clone()), "PDF");
    assert_eq!(
        render("{{ [1, 2, kind].length }} {{ { kind, on }.kind }}", data),
        "3 pdf"
    );
}

#[test]
fn whole_value_attributes_follow_html_boolean_rules() {
    let data = json!({ "on": true, "off": false, "none": null, "url": "/a?b=1&c=2" });
    assert_eq!(
        render("<input disabled=\"{{ on }}\" checked=\"{{ off }}\">", data.clone()),
        "<input disabled>"
    );
    assert_eq!(
        render("<a href=\"{{ url }}\" title=\"{{ none }}\">", data.clone()),
        "<a href=\"/a?b=1&amp;c=2\">"
    );
    assert_eq!(
        render("<div aria-expanded=\"{{ off }}\" data-open=\"{{ on }}\">", data.clone()),
        "<div aria-expanded=\"false\" data-open=\"true\">"
    );
    assert_eq!(
        render("<div class=\"a {{ on ? 'b' : '' }}\">", data.clone()),
        "<div class=\"a b\">"
    );
    assert_eq!(
        render("<div\n    hidden='{{ off }}'\n    id=\"x\">", data),
        "<div\n    id=\"x\">"
    );
}

#[test]
fn builds_classes() {
    let data = json!({ "active": true, "muted": false });
    assert_eq!(
        render("<a class=\"{{ classes('btn', { active, muted }, ['x']) }}\">", data),
        "<a class=\"btn active x\">"
    );
}

#[test]
fn leaves_at_signs_that_are_not_directives_alone() {
    let data = json!({ "on": true });
    assert_eq!(
        render("mail me@example.com @handle @@if", data.clone()),
        "mail me@example.com @handle @if"
    );
    assert_eq!(
        render(
            "<div class=\"@container @md:flex\" data-if=\"@if\"></div>",
            data.clone()
        ),
        "<div class=\"@container @md:flex\" data-if=\"@if\"></div>"
    );
    assert_eq!(
        render("<style>@media (min-width: 1px) { a { b: c } }</style>", data.clone()),
        "<style>@media (min-width: 1px) { a { b: c } }</style>"
    );
    assert_eq!(
        render("<script>if (a < b) { @if }</script>", data.clone()),
        "<script>if (a < b) { @if }</script>"
    );
    assert_eq!(render("@{{ literal }}", data), "{{ literal }}");
}

#[test]
fn drops_comments() {
    assert_eq!(render("a\n{{-- note --}}\nb {{-- inline --}}c", json!({})), "a\nb c");
}

#[test]
fn calls_application_functions() {
    let mut environment = Environment::new();
    environment.add_function("t", |args| {
        let key = args.first().and_then(Value::as_str).unwrap_or_default();
        let name = args
            .get(1)
            .and_then(Value::as_json)
            .and_then(|v| v.get("name"))
            .and_then(Json::as_str);
        Ok(Value::from(match name {
            Some(name) => format!("{key}:{name}"),
            None => key.to_owned(),
        }))
    });
    environment.add_function("icon", |args| {
        Ok(Value::safe(format!(
            "<svg data-icon=\"{}\"></svg>",
            args[0].as_str().unwrap_or_default()
        )))
    });

    let source = "{{ t('hello', { name }) }} {{ 'chats.title' | t }} {{ icon('x') }}";
    assert_eq!(
        render_in(&environment, source, json!({ "name": "<Ada>" })),
        "hello:&lt;Ada&gt; chats.title <svg data-icon=\"x\"></svg>"
    );
}

#[test]
fn reads_layers_from_last_to_first() {
    let environment = Environment::new();
    let template = environment.parse("test", "{{ a }} {{ b }}").unwrap();
    let shared: Map<String, Json> = serde_json::from_value(json!({ "a": "shared", "b": "shared" })).unwrap();
    let view: Map<String, Json> = serde_json::from_value(json!({ "a": "view" })).unwrap();
    assert_eq!(environment.render(&template, &[&shared, &view]).unwrap(), "view shared");
}

#[test]
fn renders_plain_text_unescaped() {
    let environment = Environment::new();
    let template = environment.parse("test", "{{ name }}").unwrap();
    let data: Map<String, Json> = serde_json::from_value(json!({ "name": "A & B" })).unwrap();
    assert_eq!(environment.render_text(&template, &data_ref(&data)).unwrap(), "A & B");
}

fn data_ref(data: &Map<String, Json>) -> [&Map<String, Json>; 1] {
    [data]
}

#[test]
fn reports_mismatched_and_unclosed_blocks_with_lines() {
    assert_eq!(
        parse_error("@if (a)\n@for (x of y)\n@endif"),
        "line 3: `@endif` doesn't close the `@for` from line 2"
    );
    assert_eq!(
        parse_error("ok\n@if (a)\nyes"),
        "line 2: `@if` is never closed with `@endif`"
    );
    assert_eq!(parse_error("@endfor"), "line 1: `@endfor` has no `@for` to belong to");
    assert_eq!(parse_error("@if a"), "line 1: `@if` needs parentheses, as in `@if (…)`");
    assert_eq!(
        parse_error("\n\n{{ nope() }}"),
        "line 3: there's no function or pipe named `nope`"
    );
    assert_eq!(parse_error("{{ a.nope() }}"), "line 1: there's no method named `nope`");
    assert_eq!(parse_error("{{ a +  }}"), "line 1: expected a value at the end");
    assert_eq!(
        parse_error("@for (x in y)@endfor"),
        "line 1: expected `of`, as in `@for (item of items)`"
    );
    assert_eq!(
        parse_error("ok\n@if (a)<x-slot:title>T</x-slot:title>@endif"),
        "line 2: an `<x-slot>` goes directly inside a component's tag"
    );
    assert_eq!(parse_error("@break"), "line 1: `@break` only works inside a `@for`");
    assert_eq!(
        parse_error("@for (x of y)<x-card>@continue</x-card>@endfor"),
        "line 1: `@continue` only works inside a `@for`"
    );
}

#[test]
fn reports_render_errors_with_lines() {
    let environment = Environment::new();
    let template = environment.parse("page", "\n{{ list > 1 }}").unwrap();
    let data: Map<String, Json> = serde_json::from_value(json!({ "list": [] })).unwrap();
    let error = environment.render(&template, &[&data]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "can't compare a list with a number (page, line 2, column 1)"
    );
    let error = environment.parse("page", "<p>\n  <b>{{ nope() }}</b>").unwrap_err();
    assert_eq!((error.line(), error.column()), (Some(2), Some(6)));
}
