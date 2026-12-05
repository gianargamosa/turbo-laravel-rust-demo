use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt::Write;
use std::sync::Arc;

use serde_json::{Map, Value as Json};

use crate::escape::escape_into;
use crate::expr::Op;

/// A value in a template: view data borrowed in place, or one computed while rendering.
///
/// It's kept to 32 bytes because every step of every expression returns one: scalars are
/// stored inline, data is borrowed, and computed lists and objects are shared.
#[derive(Debug, Clone)]
pub enum Value<'a> {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    /// A string that's escaped when printed.
    Str(Cow<'a, str>),
    /// Markup that's printed as it is, such as a helper's HTML.
    Safe(Cow<'a, str>),
    /// The view's data, borrowed in place.
    Json(&'a Json),
    /// A list or object computed while rendering.
    Shared(Arc<Json>),
    /// The `loop` variable inside `@for`.
    Loop(Loop),
}

/// Where a `@for` is: `loop.index`, which starts at 0, `loop.number`, which starts at 1,
/// `loop.first`, `loop.last`, `loop.even`, `loop.odd`, `loop.count`, and `loop.remaining`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loop {
    pub index: usize,
    pub count: usize,
}

/// Finds `key` in `map`. View objects are usually small, and comparing a few keys is faster
/// than hashing one.
#[inline]
pub(crate) fn lookup<'m>(map: &'m Map<String, Json>, key: &str) -> Option<&'m Json> {
    if map.len() <= 12 {
        map.iter().find_map(|(name, value)| (name == key).then_some(value))
    } else {
        map.get(key)
    }
}

#[derive(Clone, Copy)]
enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    #[expect(clippy::cast_precision_loss, reason = "mixed arithmetic is floating point")]
    const fn float(self) -> f64 {
        match self {
            Num::Int(int) => int as f64,
            Num::Float(float) => float,
        }
    }
}

impl<'a> Value<'a> {
    #[must_use]
    pub const fn null() -> Self {
        Value::Null
    }

    #[must_use]
    pub const fn borrowed(json: &'a Json) -> Self {
        Value::Json(json)
    }

    /// Takes ownership of JSON, keeping scalars inline.
    #[must_use]
    pub fn owned(json: Json) -> Self {
        match json {
            Json::Null => Value::Null,
            Json::Bool(value) => Value::Bool(value),
            Json::Number(number) => match number.as_i64() {
                Some(int) => Value::Int(int),
                None => number.as_f64().map_or(Value::Null, Value::Float),
            },
            Json::String(text) => Value::Str(Cow::Owned(text)),
            other => Value::Shared(Arc::new(other)),
        }
    }

    pub fn string(text: impl Into<Cow<'a, str>>) -> Self {
        Value::Str(text.into())
    }

    pub fn safe(markup: impl Into<Cow<'a, str>>) -> Self {
        Value::Safe(markup.into())
    }

    #[must_use]
    pub const fn bool(value: bool) -> Self {
        Value::Bool(value)
    }

    #[must_use]
    pub fn number(value: usize) -> Self {
        i64::try_from(value).map_or(Value::Null, Value::Int)
    }

    /// The value's JSON, for data and computed lists and objects.
    #[must_use]
    pub fn as_json(&self) -> Option<&Json> {
        match self {
            Value::Json(json) => Some(json),
            Value::Shared(json) => Some(json),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(text) | Value::Safe(text) => Some(text),
            _ => self.as_json()?.as_str(),
        }
    }

    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            _ => self.as_json()?.as_bool(),
        }
    }

    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self.num()? {
            Num::Int(int) => Some(int),
            Num::Float(_) => None,
        }
    }

    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        self.num().map(Num::float)
    }

    fn num(&self) -> Option<Num> {
        match self {
            Value::Int(int) => Some(Num::Int(*int)),
            Value::Float(float) => Some(Num::Float(*float)),
            _ => {
                let number = self.as_json()?.as_number()?;
                Some(
                    number
                        .as_i64()
                        .map_or_else(|| Num::Float(number.as_f64().unwrap_or(f64::NAN)), Num::Int),
                )
            }
        }
    }

    #[must_use]
    pub fn is_null(&self) -> bool {
        match self {
            Value::Null => true,
            _ => self.as_json().is_some_and(Json::is_null),
        }
    }

    /// Empty strings, lists, and objects are false, as are `0`, `false`, and `null`.
    #[must_use]
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(value) => *value,
            Value::Int(int) => *int != 0,
            Value::Float(float) => *float != 0.0,
            Value::Str(text) | Value::Safe(text) => !text.is_empty(),
            Value::Json(json) => json_truthy(json),
            Value::Shared(json) => json_truthy(json),
            Value::Loop(_) => true,
        }
    }

    #[must_use]
    pub fn into_json(self) -> Json {
        match self {
            Value::Null => Json::Null,
            Value::Bool(value) => Json::Bool(value),
            Value::Int(int) => Json::from(int),
            Value::Float(float) => serde_json::Number::from_f64(float).map_or(Json::Null, Json::Number),
            Value::Str(text) | Value::Safe(text) => Json::String(text.into_owned()),
            Value::Json(json) => json.clone(),
            Value::Shared(json) => Arc::unwrap_or_clone(json),
            Value::Loop(state) => serde_json::json!({
                "index": state.index,
                "number": state.index + 1,
                "remaining": state.count - state.index - 1,
                "first": state.index == 0,
                "last": state.index + 1 == state.count,
                "count": state.count,
            }),
        }
    }

    #[must_use]
    pub fn into_owned(self) -> Value<'static> {
        match self {
            Value::Null => Value::Null,
            Value::Bool(value) => Value::Bool(value),
            Value::Int(int) => Value::Int(int),
            Value::Float(float) => Value::Float(float),
            Value::Str(text) => Value::Str(Cow::Owned(text.into_owned())),
            Value::Safe(text) => Value::Safe(Cow::Owned(text.into_owned())),
            Value::Json(json) => Value::owned(json.clone()),
            Value::Shared(json) => Value::Shared(json),
            Value::Loop(state) => Value::Loop(state),
        }
    }

    /// The text the value prints as, unescaped.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        self.write(&mut text, false);
        text
    }

    pub(crate) fn len(&self) -> Option<usize> {
        match self {
            Value::Str(text) | Value::Safe(text) => Some(text.chars().count()),
            _ => match self.as_json()? {
                Json::String(text) => Some(text.chars().count()),
                Json::Array(items) => Some(items.len()),
                Json::Object(map) => Some(map.len()),
                _ => None,
            },
        }
    }

    /// `value.key`. Anything missing is `null`, so `a.b.c` never fails.
    pub(crate) fn member(self, key: &str) -> Value<'a> {
        match self {
            Value::Json(json) => member_of(json, key),
            Value::Shared(json) => member_of(&json, key).into_owned(),
            Value::Str(text) | Value::Safe(text) if key == "length" => Value::number(text.chars().count()),
            Value::Loop(state) => match key {
                "index" => Value::number(state.index),
                "number" => Value::number(state.index + 1),
                "count" => Value::number(state.count),
                "remaining" => Value::number(state.count - state.index - 1),
                "first" => Value::Bool(state.index == 0),
                "last" => Value::Bool(state.index + 1 == state.count),
                "even" => Value::Bool(state.index % 2 == 0),
                "odd" => Value::Bool(state.index % 2 == 1),
                _ => Value::Null,
            },
            _ => Value::Null,
        }
    }

    /// `value[key]`, by position in a list or by name in an object.
    pub(crate) fn index(self, key: &Value<'_>) -> Value<'a> {
        if let Some(name) = key.as_str() {
            return self.member(name);
        }
        let Some(position) = key.as_i64().and_then(|n| usize::try_from(n).ok()) else {
            return Value::Null;
        };
        match self {
            Value::Json(json) => json.get(position).map_or(Value::Null, Value::Json),
            Value::Shared(json) => json.get(position).cloned().map_or(Value::Null, Value::owned),
            _ => Value::Null,
        }
    }

    pub(crate) fn write(&self, out: &mut String, escape: bool) {
        match self {
            Value::Null | Value::Loop(_) => {}
            Value::Bool(true) => out.push_str("true"),
            Value::Bool(false) => out.push_str("false"),
            Value::Int(int) => write_int(out, *int),
            Value::Float(float) => {
                let _ = write!(out, "{float}");
            }
            Value::Str(text) => write_text(out, text, escape),
            Value::Safe(markup) => out.push_str(markup),
            Value::Json(json) => write_json(out, json, escape),
            Value::Shared(json) => write_json(out, json, escape),
        }
    }

    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "a boolean",
            Value::Int(_) | Value::Float(_) => "a number",
            Value::Str(_) | Value::Safe(_) => "a string",
            Value::Json(json) => json_kind(json),
            Value::Shared(json) => json_kind(json),
            Value::Loop(_) => "`loop`",
        }
    }
}

impl From<Json> for Value<'_> {
    fn from(json: Json) -> Self {
        Value::owned(json)
    }
}

impl From<String> for Value<'_> {
    fn from(text: String) -> Self {
        Value::Str(Cow::Owned(text))
    }
}

impl<'a> From<&'a str> for Value<'a> {
    fn from(text: &'a str) -> Self {
        Value::Str(Cow::Borrowed(text))
    }
}

impl From<bool> for Value<'_> {
    fn from(value: bool) -> Self {
        Value::Bool(value)
    }
}

impl From<i64> for Value<'_> {
    fn from(value: i64) -> Self {
        Value::Int(value)
    }
}

pub(crate) fn member_of<'a>(json: &'a Json, key: &str) -> Value<'a> {
    match json {
        Json::Object(map) => lookup(map, key).map_or(Value::Null, Value::Json),
        Json::Array(items) if key == "length" => Value::number(items.len()),
        Json::String(text) if key == "length" => Value::number(text.chars().count()),
        _ => Value::Null,
    }
}

fn json_truthy(json: &Json) -> bool {
    match json {
        Json::Null => false,
        Json::Bool(value) => *value,
        Json::Number(number) => number.as_f64() != Some(0.0),
        Json::String(text) => !text.is_empty(),
        Json::Array(items) => !items.is_empty(),
        Json::Object(map) => !map.is_empty(),
    }
}

const fn json_kind(json: &Json) -> &'static str {
    match json {
        Json::Null => "null",
        Json::Bool(_) => "a boolean",
        Json::Number(_) => "a number",
        Json::String(_) => "a string",
        Json::Array(_) => "a list",
        Json::Object(_) => "an object",
    }
}

fn write_text(out: &mut String, text: &str, escape: bool) {
    if escape {
        escape_into(out, text);
    } else {
        out.push_str(text);
    }
}

fn write_json(out: &mut String, json: &Json, escape: bool) {
    match json {
        Json::Null => {}
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(number) => match number.as_i64() {
            Some(int) => write_int(out, int),
            None => {
                let _ = write!(out, "{number}");
            }
        },
        Json::String(text) => write_text(out, text, escape),
        other => write_text(out, &other.to_string(), escape),
    }
}

fn write_int(out: &mut String, int: i64) {
    let mut digits = [0_u8; 20];
    let mut start = digits.len();
    let mut rest = int.unsigned_abs();
    loop {
        start -= 1;
        let digit = (rest % 10) as u8;
        digits[start] = b'0' + digit;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    if int < 0 {
        out.push('-');
    }
    for &digit in &digits[start..] {
        out.push(char::from(digit));
    }
}

#[expect(clippy::float_cmp, reason = "numbers compare exactly, as they do in JavaScript")]
pub(crate) fn equals(a: &Value<'_>, b: &Value<'_>) -> bool {
    if let (Some(x), Some(y)) = (a.as_str(), b.as_str()) {
        return x == y;
    }
    if let (Some(x), Some(y)) = (a.num(), b.num()) {
        return match (x, y) {
            (Num::Int(x), Num::Int(y)) => x == y,
            _ => x.float() == y.float(),
        };
    }
    if a.is_null() || b.is_null() {
        return a.is_null() && b.is_null();
    }
    if let (Some(x), Some(y)) = (a.as_bool(), b.as_bool()) {
        return x == y;
    }
    match (a, b) {
        (Value::Loop(x), Value::Loop(y)) => x == y,
        _ => matches!((a.as_json(), b.as_json()), (Some(x), Some(y)) if x == y),
    }
}

#[inline(never)]
pub(crate) fn compare(op: Op, a: &Value<'_>, b: &Value<'_>) -> Result<bool, String> {
    let ordering = if let (Some(x), Some(y)) = (a.as_str(), b.as_str()) {
        Some(x.cmp(y))
    } else if let (Some(x), Some(y)) = (a.num(), b.num()) {
        match (x, y) {
            (Num::Int(x), Num::Int(y)) => Some(x.cmp(&y)),
            _ => x.float().partial_cmp(&y.float()),
        }
    } else {
        return Err(format!("can't compare {} with {}", a.kind(), b.kind()));
    };
    let Some(ordering) = ordering else { return Ok(false) };
    Ok(match op {
        Op::Lt => ordering == Ordering::Less,
        Op::Le => ordering != Ordering::Greater,
        Op::Gt => ordering == Ordering::Greater,
        _ => ordering != Ordering::Less,
    })
}

#[inline(never)]
pub(crate) fn arithmetic(op: Op, a: &Value<'_>, b: &Value<'_>) -> Result<Value<'static>, String> {
    if op == Op::Add && (a.as_str().is_some() || b.as_str().is_some()) {
        let mut text = a.to_text();
        b.write(&mut text, false);
        return Ok(Value::from(text));
    }

    let (Some(x), Some(y)) = (a.num(), b.num()) else {
        let verb = match op {
            Op::Add => "add",
            Op::Sub => "subtract",
            Op::Mul => "multiply",
            Op::Div => "divide",
            _ => "take the remainder of",
        };
        return Err(format!("can't {verb} {} and {}", a.kind(), b.kind()));
    };

    if let (Num::Int(x), Num::Int(y)) = (x, y) {
        let exact = match op {
            Op::Add => x.checked_add(y),
            Op::Sub => x.checked_sub(y),
            Op::Mul => x.checked_mul(y),
            Op::Div if y != 0 && x % y == 0 => x.checked_div(y),
            Op::Rem if y != 0 => x.checked_rem(y),
            _ => None,
        };
        if let Some(result) = exact {
            return Ok(Value::Int(result));
        }
    }

    let (x, y) = (x.float(), y.float());
    let result = match op {
        Op::Add => x + y,
        Op::Sub => x - y,
        Op::Mul => x * y,
        Op::Div => x / y,
        _ => x % y,
    };
    Ok(if result.is_finite() {
        Value::Float(result)
    } else {
        Value::Null
    })
}
