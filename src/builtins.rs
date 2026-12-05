use serde_json::Value as Json;

use crate::Environment;
use crate::render::join;
use crate::time::Moment;
use crate::value::Value;

/// The most numbers `range` makes, so a template can't exhaust memory with one.
const MAX_RANGE: i64 = 1_000_000;

fn input<'v, 'a>(args: &'v [Value<'a>], name: &str) -> Result<&'v Value<'a>, String> {
    args.first().ok_or_else(|| format!("`{name}` needs a value"))
}

fn text<'v>(args: &'v [Value<'_>], name: &str) -> Result<&'v str, String> {
    let value = input(args, name)?;
    value
        .as_str()
        .ok_or_else(|| format!("`{name}` works on strings, not {}", value.kind()))
}

pub(crate) fn register(environment: &mut Environment) {
    environment.add_function("raw", |args| Ok(Value::safe(input(args, "raw")?.to_text())));
    environment.add_function("json", |args| {
        let json = input(args, "json")?.clone().into_json();
        Ok(Value::safe(script_safe(&json.to_string())))
    });
    environment.add_function("upper", |args| Ok(Value::from(text(args, "upper")?.to_uppercase())));
    environment.add_function("lower", |args| Ok(Value::from(text(args, "lower")?.to_lowercase())));
    environment.add_function("trim", |args| Ok(Value::from(text(args, "trim")?.trim().to_owned())));
    environment.add_function("length", |args| {
        let value = input(args, "length")?;
        Ok(value.len().map_or_else(Value::null, Value::number))
    });
    environment.add_function("first", |args| Ok(end(input(args, "first")?, true)));
    environment.add_function("last", |args| Ok(end(input(args, "last")?, false)));
    environment.add_function("join", |args| {
        let Some(Json::Array(items)) = input(args, "join")?.as_json() else {
            return Err("`join` works on lists".into());
        };
        let separator = args.get(1).and_then(Value::as_str).unwrap_or("");
        Ok(Value::from(join(items, separator)))
    });
    environment.add_function("round", |args| {
        let number = input(args, "round")?.as_f64().ok_or("`round` works on numbers")?;
        let digits = args.get(1).and_then(Value::as_f64).unwrap_or(0.0);
        let scale = 10_f64.powf(digits);
        let rounded = (number * scale).round() / scale;
        Ok(if digits <= 0.0 && rounded.abs() < 9e15 {
            #[expect(clippy::cast_possible_truncation, reason = "checked to fit above")]
            Value::owned(Json::from(rounded as i64))
        } else {
            Value::owned(serde_json::Number::from_f64(rounded).map_or(Json::Null, Json::Number))
        })
    });
    environment.add_function("range", |args| {
        let bound = |index: usize| args.get(index).and_then(Value::as_i64);
        let (start, end) = match (bound(0), bound(1)) {
            (Some(start), Some(end)) => (start, end),
            (Some(end), None) => (0, end),
            _ => return Err("`range` takes a start and an end, as in `range(1, 7)`".into()),
        };
        if end.saturating_sub(start) > MAX_RANGE {
            return Err(format!("`range` makes at most {MAX_RANGE} numbers"));
        }
        Ok(Value::owned(Json::Array((start..end).map(Json::from).collect())))
    });
    environment.add_function("where", |args| {
        let Some(Json::Array(items)) = input(args, "where")?.as_json() else {
            return Err("`where` works on lists".into());
        };
        let key = args
            .get(1)
            .and_then(Value::as_str)
            .ok_or("`where` needs a key, as in `where:'status':'done'`")?;
        let wanted = args.get(2).cloned().unwrap_or(Value::Bool(true));
        let matches = |item: &Json| {
            let value = crate::value::member_of(item, key);
            match wanted.as_json() {
                Some(Json::Array(options)) => options
                    .iter()
                    .any(|option| crate::value::equals(&value, &Value::Json(option))),
                _ => crate::value::equals(&value, &wanted),
            }
        };
        Ok(Value::owned(Json::Array(
            items.iter().filter(|item| matches(item)).cloned().collect(),
        )))
    });
    register_attributes(environment);
    register_formatting(environment);
    register_markup(environment);
}

fn register_attributes(environment: &mut Environment) {
    environment.add_function("attrs", |args| {
        let attributes = match input(args, "attrs")?.as_json() {
            Some(Json::Object(attributes)) => Some(attributes),
            None | Some(Json::Null) => None,
            Some(_) => return Err("`attrs` works on objects, such as a component's `attributes`".into()),
        };
        let mut except = Vec::new();
        let mut defaults = None;
        for arg in &args[1..] {
            match (arg.as_str(), arg.as_json()) {
                (Some(name), _) => except.push(name),
                (None, Some(Json::Object(map))) => defaults = Some(map),
                _ => return Err("`attrs` takes names to leave out and an object of defaults".into()),
            }
        }

        let empty = serde_json::Map::new();
        let attributes = attributes.unwrap_or(&empty);
        let mut html = String::new();
        let mut write = |name: &str, value: &Json| {
            if !except.contains(&name) {
                write_attribute(&mut html, name, value);
            }
        };
        // Like Blade's `$attributes->merge(..)`: a default `class` or `style` goes before the
        // given one, and any other given attribute replaces its default.
        if let Some(defaults) = defaults {
            for (name, default) in defaults {
                match (name.as_str(), attributes.get(name)) {
                    ("class" | "style", Some(given)) => {
                        let separator = if name == "class" { " " } else { "; " };
                        let joined = [default, given]
                            .into_iter()
                            .filter_map(|value| value.as_str().map(str::trim))
                            .map(|value| {
                                if name == "style" {
                                    value.trim_end_matches(';')
                                } else {
                                    value
                                }
                            })
                            .filter(|value| !value.is_empty())
                            .collect::<Vec<_>>()
                            .join(separator);
                        write(name, &Json::String(joined));
                    }
                    (_, Some(given)) => write(name, given),
                    (_, None) => write(name, default),
                }
            }
        }
        for (name, value) in attributes {
            if !defaults.is_some_and(|defaults| defaults.contains_key(name)) {
                write(name, value);
            }
        }
        Ok(Value::safe(html))
    });
}

fn write_attribute(html: &mut String, name: &str, value: &Json) {
    match value {
        Json::Null | Json::Bool(false) => {}
        Json::Bool(true) => {
            html.push(' ');
            html.push_str(name);
        }
        value => {
            html.push(' ');
            html.push_str(name);
            html.push_str("=\"");
            Value::borrowed(value).write(html, true);
            html.push('"');
        }
    }
}

/// The pipes that format text, numbers, sizes, and dates for display.
fn register_formatting(environment: &mut Environment) {
    environment.add_function("truncate", |args| {
        let text = text(args, "truncate")?;
        let limit = args
            .get(1)
            .and_then(Value::as_i64)
            .and_then(|limit| usize::try_from(limit).ok())
            .ok_or("`truncate` needs a length, as in `truncate:100`")?;
        let end = args.get(2).and_then(Value::as_str).unwrap_or("…");
        match text.char_indices().nth(limit) {
            None => Ok(Value::from(text.to_owned())),
            Some((cut, _)) => Ok(Value::from(format!("{}{end}", text[..cut].trim_end()))),
        }
    });
    environment.add_function("number", |args| {
        let number = input(args, "number")?.as_f64().ok_or("`number` works on numbers")?;
        let decimals = args
            .get(1)
            .and_then(Value::as_i64)
            .and_then(|decimals| usize::try_from(decimals).ok())
            .unwrap_or(0)
            .min(20);
        let point = args.get(2).and_then(Value::as_str).unwrap_or(".");
        let thousands = args.get(3).and_then(Value::as_str).unwrap_or(",");
        Ok(Value::from(format_number(number, decimals, point, thousands)))
    });
    environment.add_function("filesize", |args| {
        let bytes = input(args, "filesize")?.as_f64().ok_or("`filesize` works on numbers")?;
        Ok(Value::from(filesize(bytes)))
    });
    environment.add_function("date", |args| {
        let format = args.get(1).and_then(Value::as_str).unwrap_or("%Y-%m-%d");
        Ok(Moment::of(input(args, "date")?).map_or(Value::Null, |moment| Value::from(moment.format(format))))
    });
    environment.add_function("ago", |args| {
        Ok(Moment::of(input(args, "ago")?).map_or(Value::Null, |moment| Value::from(moment.ago(Moment::now()))))
    });
}

fn register_markup(environment: &mut Environment) {
    environment.add_function("classes", |args| {
        let mut classes = String::new();
        for arg in args {
            add_classes(&mut classes, arg);
        }
        Ok(Value::from(classes))
    });
    environment.add_function("styles", |args| {
        let mut declarations = Vec::new();
        for arg in args {
            add_styles(&mut declarations, arg);
        }
        Ok(Value::from(declarations.join("; ")))
    });
}

/// `styles('color: red', { 'font-weight: bold': strong })` joins declarations as `classes`
/// joins classes.
fn add_styles(declarations: &mut Vec<String>, value: &Value<'_>) {
    let mut push = |declaration: &str| {
        let declaration = declaration.trim().trim_end_matches(';').trim_end();
        if !declaration.is_empty() {
            declarations.push(declaration.to_owned());
        }
    };
    if let Some(text) = value.as_str() {
        push(text);
        return;
    }
    match value.as_json() {
        Some(Json::Object(map)) => {
            for (declaration, on) in map {
                if Value::borrowed(on).is_truthy() {
                    push(declaration);
                }
            }
        }
        Some(Json::Array(items)) => {
            for item in items {
                add_styles(declarations, &Value::borrowed(item));
            }
        }
        _ => {}
    }
}

fn end(value: &Value<'_>, first: bool) -> Value<'static> {
    if let Some(Json::Array(items)) = value.as_json() {
        let item = if first { items.first() } else { items.last() };
        return item.cloned().map_or_else(Value::null, Value::owned);
    }
    let Some(text) = value.as_str() else {
        return Value::null();
    };
    let c = if first {
        text.chars().next()
    } else {
        text.chars().next_back()
    };
    c.map_or_else(Value::null, |c| Value::from(c.to_string()))
}

/// `classes('btn', { active: on }, ['a', 'b'])` joins strings, list items, and the keys whose
/// values are truthy.
fn add_classes(classes: &mut String, value: &Value<'_>) {
    let mut push = |class: &str| {
        if !class.is_empty() {
            if !classes.is_empty() {
                classes.push(' ');
            }
            classes.push_str(class);
        }
    };

    if let Some(text) = value.as_str() {
        push(text.trim());
        return;
    }
    match value.as_json() {
        Some(Json::Object(map)) => {
            for (class, on) in map {
                if Value::borrowed(on).is_truthy() {
                    push(class);
                }
            }
        }
        Some(Json::Array(items)) => {
            for item in items {
                add_classes(classes, &Value::borrowed(item));
            }
        }
        _ => {}
    }
}

/// JSON that's safe to print inside a `<script>`: `<`, `>`, `&`, and `'` become `\u` escapes,
/// which only ever occur inside JSON strings, so a value can't close the tag or a string
/// around it. U+2028 and U+2029 are escaped too, since older JavaScript ends lines at them.
fn script_safe(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        match c {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\'' => out.push_str("\\u0027"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
    out
}

/// `1234567.891` with 2 decimals as `1,234,567.89`.
fn format_number(number: f64, decimals: usize, point: &str, thousands: &str) -> String {
    let fixed = format!("{:.*}", decimals, number.abs());
    let (whole, fraction) = fixed.split_once('.').unwrap_or((&fixed, ""));
    let mut out = String::with_capacity(fixed.len() + whole.len() / 3 + 1);
    if number < 0.0 && fixed.bytes().any(|b| matches!(b, b'1'..=b'9')) {
        out.push('-');
    }
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            out.push_str(thousands);
        }
        out.push(digit);
    }
    if !fraction.is_empty() {
        out.push_str(point);
        out.push_str(fraction);
    }
    out
}

/// A size in bytes with a binary unit and at most one decimal: `1.5 MB`.
fn filesize(bytes: f64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut size = bytes;
    let mut unit = 0;
    while size.abs() >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    let rounded = format!("{size:.1}");
    let rounded = rounded.strip_suffix(".0").unwrap_or(&rounded);
    format!("{rounded} {}", UNITS[unit])
}
