use std::borrow::Cow;
use std::cell::RefCell;
use std::sync::Arc;

use serde_json::{Map, Value as Json};

use crate::expr::{Expr, Method, Op, Root};
use crate::parse::{Fail, Node, Span};
use crate::value::{Loop, Value, arithmetic, compare, equals, lookup, member_of};
use crate::{Environment, Error, Loader, Template};

/// Includes and components nest this deep at most, which stops a template that includes itself.
const MAX_DEPTH: usize = 64;

/// What one render shares across the templates it renders.
pub(crate) struct Run<'a> {
    pub(crate) environment: &'a Environment,
    pub(crate) loader: Option<&'a dyn Loader>,
    pub(crate) escape: bool,
    pub(crate) max_output: usize,
    /// What `@push` and `@prepend` added to each stack, in the order they rendered.
    pub(crate) stacks: RefCell<Vec<Pushed>>,
    /// Whether a `@stack` left a marker in the output to fill in at the end.
    pub(crate) has_stacks: std::cell::Cell<bool>,
    /// The `@once` blocks already rendered, by template and offset. Templates are told apart
    /// by name, since a loader may parse one again for each use.
    pub(crate) once: RefCell<Vec<(Box<str>, u32)>>,
}

pub(crate) struct Pushed {
    stack: String,
    text: String,
    prepend: bool,
}

/// How a run of nodes ended: normally, or at a `@break` or `@continue` for the loop around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Next,
    Break,
    Continue,
}

/// A `@stack` writes this marker with the stack's name between the two characters, and the
/// render swaps the stack in once every `@push` has run, including those below it on the page.
/// The characters are from Unicode's private use area, which text doesn't contain.
pub(crate) const STACK_OPEN: char = '\u{F0001}';
pub(crate) const STACK_CLOSE: char = '\u{F0002}';

/// Swaps each `@stack` marker in `out` for what was pushed to the stack.
pub(crate) fn fill_stacks(run: &Run<'_>, out: &mut String) {
    let stacks = run.stacks.borrow();
    let mut filled = String::with_capacity(out.len() + stacks.iter().map(|pushed| pushed.text.len()).sum::<usize>());
    let mut rest = out.as_str();
    while let Some(open) = rest.find(STACK_OPEN) {
        let Some(close) = rest[open..].find(STACK_CLOSE) else {
            break;
        };
        filled.push_str(&rest[..open]);
        let name = &rest[open + STACK_OPEN.len_utf8()..open + close];
        // Each `@prepend` goes before the ones that rendered earlier, as well as every `@push`.
        let prepended = stacks.iter().rev().filter(|pushed| pushed.prepend);
        let pushed = stacks.iter().filter(|pushed| !pushed.prepend);
        for pushed in prepended.chain(pushed) {
            if pushed.stack == name {
                filled.push_str(&pushed.text);
            }
        }
        rest = &rest[open + close + STACK_CLOSE.len_utf8()..];
    }
    filled.push_str(rest);
    *out = filled;
}

/// The names a template sees besides its locals: the view's data, and what an include or a
/// component adds on top. Values are searched before maps, last first, then the parent.
pub(crate) struct Data<'a> {
    pub(crate) maps: Vec<&'a Map<String, Json>>,
    pub(crate) values: Vec<(&'a str, Value<'a>)>,
    pub(crate) parent: Option<&'a Data<'a>>,
}

impl<'a> Data<'a> {
    fn get(&self, name: &str) -> Value<'a> {
        let mut data: &Data<'a> = self;
        loop {
            if let Some((_, value)) = data.values.iter().rev().find(|(key, _)| *key == name) {
                return value.clone();
            }
            if let Some(json) = data.maps.iter().rev().find_map(|map| lookup(map, name)) {
                return Value::Json(json);
            }
            match data.parent {
                Some(parent) => data = parent,
                None => return Value::Null,
            }
        }
    }
}

/// A failure in the template being rendered, at an offset, or one already placed in another
/// template, such as an included one.
pub(crate) enum Failure {
    Here(String, u32),
    Located(Box<Error>),
}

impl From<Fail> for Failure {
    fn from((message, at): Fail) -> Self {
        Self::Here(message, at)
    }
}

impl Failure {
    pub(crate) fn locate(self, template: &Template) -> Error {
        match self {
            Self::Here(message, at) => template.error(message, at),
            Self::Located(error) => *error,
        }
    }

    fn placed(self, template: &Template) -> Self {
        Self::Located(Box::new(self.locate(template)))
    }
}

/// Renders `template`, or only its `block`, after following its `@extends` to the layout at
/// the root.
pub(crate) fn render<'a>(
    run: &'a Run<'a>,
    template: &'a Template,
    data: &'a Data<'a>,
    block: Option<&str>,
    depth: usize,
    out: &mut String,
) -> Result<(), Failure> {
    let mut layouts: Vec<Arc<Template>> = Vec::new();
    loop {
        let last = layouts.last().map_or(template, |layout| &**layout);
        let Some((extends, at)) = &last.parsed.extends else {
            break;
        };
        let name = Renderer::new(run, last, data, depth)
            .eval(extends)
            .map_err(|message| Failure::Here(message, *at).placed(last))?
            .to_text();
        if layouts.len() >= MAX_DEPTH {
            return Err(Failure::Here("these templates extend each other in a loop".into(), *at).placed(last));
        }
        let layout = load(run, &name).map_err(|message| Failure::Here(message, *at).placed(last))?;
        layouts.push(layout);
    }

    let chain: Vec<&Template> = std::iter::once(template)
        .chain(layouts.iter().map(|layout| &**layout))
        .collect();

    if let Some(name) = block {
        let Some((position, index)) = find_block(&chain, name, 0) else {
            return Err(Failure::Located(Box::new(Error::new(
                format!("there's no block named `{name}`"),
                template.name(),
            ))));
        };
        return render_block(run, &chain, position, index, data, depth, out);
    }

    let position = chain.len() - 1;
    let root = chain[position];
    let mut renderer = Renderer::new(run, root, data, depth);
    renderer.chain = &chain;
    renderer.position = position;
    renderer
        .nodes(&root.parsed.nodes, out)
        .map(|_| ())
        .map_err(|failure| failure.placed(root))
}

/// The first template in `chain` from `from` that defines the block `name`, and the block's index.
fn find_block(chain: &[&Template], name: &str, from: usize) -> Option<(usize, usize)> {
    chain.iter().enumerate().skip(from).find_map(|(position, template)| {
        let index = template.parsed.blocks.iter().position(|block| &*block.name == name)?;
        Some((position, index))
    })
}

fn render_block<'a>(
    run: &'a Run<'a>,
    chain: &'a [&'a Template],
    position: usize,
    index: usize,
    data: &'a Data<'a>,
    depth: usize,
    out: &mut String,
) -> Result<(), Failure> {
    let template = chain[position];
    let block = &template.parsed.blocks[index];
    let mut renderer = Renderer::new(run, template, data, depth);
    renderer.chain = chain;
    renderer.position = position;
    renderer.block = Some(&block.name);
    renderer
        .nodes(&block.body, out)
        .map(|_| ())
        .map_err(|failure| failure.placed(template))
}

fn load(run: &Run<'_>, name: &str) -> Result<Arc<Template>, String> {
    let loader = run
        .loader
        .ok_or_else(|| format!("can't load `{name}`: this render has no loader for other templates"))?;
    let template = loader.load(name).map_err(|error| error.to_string())?;
    if template.environment != run.environment.id {
        return Err(format!("the template `{name}` was parsed by another environment"));
    }
    Ok(template)
}

pub(crate) struct Renderer<'a> {
    run: &'a Run<'a>,
    template: &'a Template,
    source: &'a str,
    data: &'a Data<'a>,
    locals: Vec<Value<'a>>,
    escape: bool,
    depth: usize,
    /// The templates from this one to the root layout, and where this one is among them.
    chain: &'a [&'a Template],
    position: usize,
    /// The block being rendered, for `@parent`.
    block: Option<&'a str>,
}

impl<'a> Renderer<'a> {
    fn new(run: &'a Run<'a>, template: &'a Template, data: &'a Data<'a>, depth: usize) -> Self {
        Self {
            run,
            template,
            source: &template.source,
            data,
            locals: Vec::with_capacity(16),
            escape: run.escape,
            depth,
            chain: &[],
            position: 0,
            block: None,
        }
    }

    pub(crate) fn nodes(&mut self, nodes: &'a [Node], out: &mut String) -> Result<Flow, Failure> {
        let base = self.locals.len();
        for node in nodes {
            let flow = self.node(node, out)?;
            if flow != Flow::Next {
                self.locals.truncate(base);
                return Ok(flow);
            }
        }
        self.locals.truncate(base);
        Ok(Flow::Next)
    }

    fn node(&mut self, node: &'a Node, out: &mut String) -> Result<Flow, Failure> {
        match node {
            Node::Text(text) => out.push_str(text.get(self.source)),
            Node::Print(expr, line) => {
                let escape = self.escape;
                self.with(expr, |value| value.write(out, escape)).map_err(at(*line))?;
            }
            Node::PrintInAttribute(expr, line) => {
                let escape = self.escape;
                self.with(expr, |value| write_in_attribute(value, out, escape))
                    .map_err(at(*line))?;
            }
            Node::Attr {
                prefix,
                name,
                keeps_booleans,
                value,
                at: line,
            } => self
                .with(value, |value| {
                    self.attribute(*prefix, *name, *keeps_booleans, value, out);
                })
                .map_err(at(*line))?,
            Node::If { branches, otherwise } => {
                for (condition, line, body) in branches {
                    if self.eval(condition).map_err(at(*line))?.is_truthy() {
                        return self.nodes(body, out);
                    }
                }
                return self.nodes(otherwise, out);
            }
            Node::For {
                keyed,
                items,
                body,
                empty,
                at: line,
            } => {
                let items = self.eval(items).map_err(at(*line))?;
                if self.each(items, *keyed, body, out, *line)? == 0 {
                    self.nodes(empty, out)?;
                }
            }
            Node::Switch {
                subject,
                cases,
                default,
                at: line,
            } => {
                let subject = self.eval(subject).map_err(at(*line))?;
                for (values, body) in cases {
                    for value in values {
                        if equals(&subject, &self.eval(value).map_err(at(*line))?) {
                            return self.nodes(body, out);
                        }
                    }
                }
                return self.nodes(default, out);
            }
            Node::Let(value, line) => {
                let value = self.eval(value).map_err(at(*line))?;
                self.locals.push(value);
            }
            Node::Break(condition, line) => return self.loop_control(condition.as_ref(), *line, Flow::Break),
            Node::Continue(condition, line) => return self.loop_control(condition.as_ref(), *line, Flow::Continue),
            Node::Push { name, body, prepend } => self.push(name, body, *prepend)?,
            Node::Once { body, at } => {
                let key = (Box::from(self.template.name()), *at);
                let first = {
                    let mut once = self.run.once.borrow_mut();
                    let first = !once.contains(&key);
                    if first {
                        once.push(key);
                    }
                    first
                };
                if first {
                    let flow = self.nodes(body, out)?;
                    if flow != Flow::Next {
                        return Ok(flow);
                    }
                }
            }
            Node::Stack(name) => {
                self.run.has_stacks.set(true);
                out.push(STACK_OPEN);
                out.push_str(name);
                out.push(STACK_CLOSE);
            }
            Node::Block(index) => {
                let name = &self.template.parsed.blocks[*index].name;
                let (position, index) = find_block(self.chain, name, 0).unwrap_or((self.position, *index));
                render_block(self.run, self.chain, position, index, self.data, self.depth, out)?;
            }
            Node::Parent => {
                if let Some(name) = self.block
                    && let Some((position, index)) = find_block(self.chain, name, self.position + 1)
                {
                    render_block(self.run, self.chain, position, index, self.data, self.depth, out)?;
                }
            }
            Node::Include { name, with, locals, at } => self.include(name, with.as_ref(), locals, *at, out)?,
            Node::Component {
                name,
                attributes,
                slots,
                body,
                at,
            } => self.component(name, attributes, slots, body, *at, out)?,
            Node::Slot { at, .. } => {
                return Err(Failure::Here(
                    "an `<x-slot>` goes directly inside a component's tag".into(),
                    *at,
                ));
            }
        }
        Ok(Flow::Next)
    }

    /// An attribute whose whole value is one `{{ }}`, which HTML's boolean rules apply to.
    #[inline]
    fn attribute(&self, prefix: Span, name: Span, keeps_booleans: bool, value: &Value<'_>, out: &mut String) {
        match value.as_bool() {
            _ if value.is_null() => {}
            Some(false) if !keeps_booleans => {}
            Some(true) if !keeps_booleans => {
                out.push_str(prefix.get(self.source));
                out.push_str(name.get(self.source));
            }
            _ => {
                out.push_str(prefix.get(self.source));
                out.push_str(name.get(self.source));
                out.push_str("=\"");
                write_in_attribute(value, out, true);
                out.push('"');
            }
        }
    }

    fn loop_control(&self, condition: Option<&'a Expr>, line: u32, flow: Flow) -> Result<Flow, Failure> {
        let stops = match condition {
            Some(condition) => self.eval(condition).map_err(at(line))?.is_truthy(),
            None => true,
        };
        Ok(if stops { flow } else { Flow::Next })
    }

    fn push(&mut self, name: &str, body: &'a [Node], prepend: bool) -> Result<(), Failure> {
        let mut text = String::new();
        self.nodes(body, &mut text)?;
        self.run.stacks.borrow_mut().push(Pushed {
            stack: name.to_owned(),
            text,
            prepend,
        });
        Ok(())
    }

    fn check_output(&self, out: &str, at: u32) -> Result<(), Failure> {
        if out.len() > self.run.max_output {
            return Err(Failure::Here(
                format!("the output grew past its limit of {} bytes", self.run.max_output),
                at,
            ));
        }
        Ok(())
    }

    fn nested(&self, name: &str, at: u32) -> Result<Arc<Template>, Failure> {
        if self.depth >= MAX_DEPTH {
            return Err(Failure::Here(
                format!("`{name}` is nested too deeply: does a template include itself?"),
                at,
            ));
        }
        load(self.run, name).map_err(|message| Failure::Here(message, at))
    }

    fn include(
        &mut self,
        name: &'a Expr,
        with: Option<&'a Expr>,
        locals: &'a [(Box<str>, usize)],
        at: u32,
        out: &mut String,
    ) -> Result<(), Failure> {
        let name = self.eval(name).map_err(at_offset(at))?.to_text();
        let with = with.map(|with| self.eval(with)).transpose().map_err(at_offset(at))?;
        let template = self.nested(&name, at)?;
        self.check_output(out, at)?;

        let mut values: Vec<(&str, Value<'_>)> = locals
            .iter()
            .map(|(local, slot)| (&**local, self.locals[*slot].clone()))
            .collect();
        match &with {
            None | Some(Value::Null) => {}
            Some(value) => match value.as_json() {
                Some(Json::Object(map)) => {
                    values.extend(map.iter().map(|(key, value)| (key.as_str(), Value::Json(value))));
                }
                _ => {
                    return Err(Failure::Here(
                        format!("`@include` takes an object to add, not {}", value.kind()),
                        at,
                    ));
                }
            },
        }

        let data = Data {
            maps: Vec::new(),
            values,
            parent: Some(self.data),
        };
        render(self.run, &template, &data, None, self.depth + 1, out)
    }

    fn component(
        &mut self,
        name: &str,
        attributes: &'a [(Span, Expr)],
        slots: &'a [(Box<str>, Vec<Node>)],
        body: &'a [Node],
        at: u32,
        out: &mut String,
    ) -> Result<(), Failure> {
        self.check_output(out, at)?;
        let mut slot = String::new();
        self.nodes(body, &mut slot)?;

        let template = self.nested(name, at)?;
        let props = template.parsed.props.as_ref();

        let mut values = Vec::with_capacity(attributes.len() + slots.len() + 2);
        for (name, body) in slots {
            let mut text = String::new();
            self.nodes(body, &mut text)?;
            values.push((&**name, Value::safe(text)));
        }
        let mut object = Map::new();
        let mut given = Vec::new();
        for (attribute, value) in attributes {
            let attribute = attribute.get(self.source);
            let value = self.eval(value).map_err(at_offset(at))?;
            match props {
                Some(props) if props.names.iter().any(|(prop, _)| **prop == *attribute) => {
                    given.push((attribute, value));
                }
                Some(_) => {
                    object.insert(attribute.to_owned(), value.into_json());
                }
                None => {
                    object.insert(attribute.to_owned(), value.clone().into_json());
                    values.push((attribute, value));
                }
            }
        }
        values.push(("attributes", Value::Shared(Arc::new(Json::Object(object)))));
        values.push(("slot", Value::safe(slot)));

        if let Some(props) = props {
            // Defaults are the component's expressions, evaluated with the data around its tag.
            let defaults = Renderer::new(self.run, &template, self.data, self.depth + 1);
            // A named slot fills the prop of its name, which a default mustn't hide.
            for (prop, default) in props
                .names
                .iter()
                .filter(|(prop, _)| !slots.iter().any(|(slot, _)| slot == prop))
            {
                let value = match given.iter().position(|(name, _)| *name == &**prop) {
                    Some(index) => given.swap_remove(index).1,
                    None => defaults
                        .eval(default)
                        .map_err(|message| Failure::Here(message, props.at).placed(&template))?
                        .into_owned(),
                };
                values.push((&**prop, value));
            }
        }

        let data = Data {
            maps: Vec::new(),
            values,
            parent: Some(self.data),
        };
        render(self.run, &template, &data, None, self.depth + 1, out)
    }

    fn each(
        &mut self,
        items: Value<'a>,
        keyed: bool,
        body: &'a [Node],
        out: &mut String,
        line: u32,
    ) -> Result<usize, Failure> {
        let base = self.locals.len();
        let needs_key = || {
            (
                "loop over an object with `@for (key, value of object)`".to_owned(),
                line,
            )
        };
        // The loop's slots are made once and overwritten on each pass.
        let slots = if keyed { 3 } else { 2 };
        self.locals.resize(base + slots, Value::Null);

        let count = match items {
            Value::Json(json) => match json {
                Json::Array(list) => {
                    for (index, item) in list.iter().enumerate() {
                        let key = keyed.then(|| Value::number(index));
                        if self.iteration(base, key, Value::Json(item), index, list.len(), body, out, line)? {
                            break;
                        }
                    }
                    list.len()
                }
                Json::Object(map) => {
                    if !keyed {
                        return Err(needs_key().into());
                    }
                    for (index, (key, item)) in map.iter().enumerate() {
                        let key = Some(Value::from(key.as_str()));
                        if self.iteration(base, key, Value::Json(item), index, map.len(), body, out, line)? {
                            break;
                        }
                    }
                    map.len()
                }
                Json::Null => 0,
                other => {
                    return Err(Failure::Here(
                        format!("can't loop over {}", Value::Json(other).kind()),
                        line,
                    ));
                }
            },
            Value::Shared(json) => match std::sync::Arc::unwrap_or_clone(json) {
                Json::Array(list) => {
                    let count = list.len();
                    for (index, item) in list.into_iter().enumerate() {
                        let key = keyed.then(|| Value::number(index));
                        if self.iteration(base, key, Value::owned(item), index, count, body, out, line)? {
                            break;
                        }
                    }
                    count
                }
                Json::Object(map) => {
                    if !keyed {
                        return Err(needs_key().into());
                    }
                    let count = map.len();
                    for (index, (key, item)) in map.into_iter().enumerate() {
                        let item = Value::owned(item);
                        if self.iteration(base, Some(Value::from(key)), item, index, count, body, out, line)? {
                            break;
                        }
                    }
                    count
                }
                other => {
                    return Err(Failure::Here(
                        format!("can't loop over {}", Value::owned(other).kind()),
                        line,
                    ));
                }
            },
            Value::Null => 0,
            other => return Err(Failure::Here(format!("can't loop over {}", other.kind()), line)),
        };

        self.locals.truncate(base);
        Ok(count)
    }

    /// Renders one pass of a loop. Returns whether the loop should stop, at a `@break`.
    #[expect(clippy::too_many_arguments, reason = "one pass's state, kept on the stack")]
    #[inline]
    fn iteration(
        &mut self,
        base: usize,
        key: Option<Value<'a>>,
        item: Value<'a>,
        index: usize,
        count: usize,
        body: &'a [Node],
        out: &mut String,
        line: u32,
    ) -> Result<bool, Failure> {
        let mut slot = base;
        if let Some(key) = key {
            self.locals[slot] = key;
            slot += 1;
        }
        self.locals[slot] = item;
        self.locals[slot + 1] = Value::Loop(Loop { index, count });
        let flow = self.nodes(body, out)?;
        self.check_output(out, line)?;
        Ok(flow == Flow::Break)
    }

    fn global(&self, name: &str) -> Value<'a> {
        self.data.get(name)
    }

    /// Calls `f` with the expression's value, without copying a local such as a `@let`.
    fn with<R>(&self, expr: &'a Expr, f: impl FnOnce(&Value<'a>) -> R) -> Result<R, String> {
        match expr {
            Expr::Local(slot) => Ok(f(&self.locals[*slot])),
            _ => Ok(f(&self.eval(expr)?)),
        }
    }

    /// Calls a function with its arguments on the stack when there are few of them.
    #[inline(never)]
    fn call(&self, function: usize, first: Option<&'a Expr>, rest: &'a [Expr]) -> Result<Value<'a>, String> {
        let function = &self.run.environment.functions[function];
        let mut exprs = first.into_iter().chain(rest);
        let mut next = || exprs.next().map(|expr| self.eval(expr)).transpose();
        let count = usize::from(first.is_some()) + rest.len();
        match count {
            0 => function(&[]),
            1 => function(&[next()?.unwrap_or_else(Value::null)]),
            2 => {
                let a = next()?.unwrap_or_else(Value::null);
                function(&[a, next()?.unwrap_or_else(Value::null)])
            }
            3 => {
                let a = next()?.unwrap_or_else(Value::null);
                let b = next()?.unwrap_or_else(Value::null);
                function(&[a, b, next()?.unwrap_or_else(Value::null)])
            }
            _ => {
                let mut args = Vec::with_capacity(count);
                while let Some(arg) = next()? {
                    args.push(arg);
                }
                function(&args)
            }
        }
    }

    fn eval(&self, expr: &'a Expr) -> Result<Value<'a>, String> {
        Ok(match expr {
            Expr::Null => Value::Null,
            Expr::Bool(value) => Value::Bool(*value),
            Expr::Int(int) => Value::Int(*int),
            Expr::Float(float) => Value::Float(*float),
            Expr::Lit(json) => Value::borrowed(json),
            Expr::Str(text) => Value::Str(Cow::Borrowed(text.get(self.source))),
            Expr::Local(slot) => self.locals[*slot].clone(),
            Expr::Var(name) => self.global(name.get(self.source)),
            Expr::Path(root, keys) => {
                let root = match root {
                    Root::Local(slot) => &self.locals[*slot],
                    Root::Var(name) => {
                        return Ok(match self.global(name.get(self.source)) {
                            Value::Json(json) => walk(json, keys, self.source),
                            other => keys.iter().fold(other, |value, key| value.member(key.get(self.source))),
                        });
                    }
                };
                match root {
                    Value::Json(json) => walk(json, keys, self.source),
                    other => keys
                        .iter()
                        .fold(other.clone(), |value, key| value.member(key.get(self.source))),
                }
            }
            Expr::Member(target, key) => self.eval(target)?.member(key.get(self.source)),
            Expr::Index(target, key) => {
                let target = self.eval(target)?;
                target.index(&self.eval(key)?)
            }
            Expr::Call(function, args) => self.call(*function, None, args)?,
            Expr::Pipe(input, function, args) => self.call(*function, Some(input), args)?,
            Expr::Method(target, method, args) => self.method(target, *method, args)?,
            Expr::Not(operand) => Value::bool(!self.eval(operand)?.is_truthy()),
            Expr::Neg(operand) => {
                let operand = self.eval(operand)?;
                arithmetic(Op::Sub, &Value::Int(0), &operand)?
            }
            Expr::Binary(op, lhs, rhs) => {
                let lhs = self.eval(lhs)?;
                match op {
                    Op::And if !lhs.is_truthy() => lhs,
                    Op::Or if lhs.is_truthy() => lhs,
                    Op::Coalesce if !lhs.is_null() => lhs,
                    Op::And | Op::Or | Op::Coalesce => self.eval(rhs)?,
                    Op::Eq => Value::bool(equals(&lhs, &self.eval(rhs)?)),
                    Op::Ne => Value::bool(!equals(&lhs, &self.eval(rhs)?)),
                    Op::Lt | Op::Le | Op::Gt | Op::Ge => Value::bool(compare(*op, &lhs, &self.eval(rhs)?)?),
                    Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem => arithmetic(*op, &lhs, &self.eval(rhs)?)?,
                }
            }
            Expr::Ternary(condition, then, otherwise) => {
                if self.eval(condition)?.is_truthy() {
                    self.eval(then)?
                } else {
                    self.eval(otherwise)?
                }
            }
            Expr::Array(items) => self.array(items)?,
            Expr::Concat(parts) => {
                let mut text = String::new();
                for part in parts {
                    self.eval(part)?.write(&mut text, false);
                }
                Value::from(text)
            }
            Expr::Object(pairs) => self.object(pairs)?,
        })
    }

    // The rarer expressions live outside `eval`, which keeps its stack frame small, since every
    // step of every expression goes through it.

    #[inline(never)]
    fn method(&self, target: &'a Expr, method: Method, args: &'a [Expr]) -> Result<Value<'a>, String> {
        let target = self.eval(target)?;
        let args = args.iter().map(|arg| self.eval(arg)).collect::<Result<Vec<_>, _>>()?;
        call_method(method, &target, &args)
    }

    #[inline(never)]
    fn array(&self, items: &'a [Expr]) -> Result<Value<'a>, String> {
        let items = items.iter().map(|item| self.eval(item).map(Value::into_json));
        Ok(Value::owned(Json::Array(items.collect::<Result<_, _>>()?)))
    }

    #[inline(never)]
    fn object(&self, pairs: &'a [(Box<str>, Expr)]) -> Result<Value<'a>, String> {
        let pairs = pairs
            .iter()
            .map(|(key, value)| Ok((key.to_string(), self.eval(value)?.into_json())));
        Ok(Value::owned(Json::Object(pairs.collect::<Result<_, String>>()?)))
    }
}

/// Follows `keys` through borrowed JSON, so reading `message.author.name` copies nothing.
fn walk<'a>(mut json: &'a Json, keys: &[Span], source: &str) -> Value<'a> {
    for (index, key) in keys.iter().enumerate() {
        match member_of(json, key.get(source)) {
            Value::Json(value) => json = value,
            other => {
                return keys[index + 1..]
                    .iter()
                    .fold(other, |value, key| value.member(key.get(source)));
            }
        }
    }
    Value::Json(json)
}

fn at(line: u32) -> impl Fn(String) -> Fail {
    move |message| (message, line)
}

fn at_offset(at: u32) -> impl Fn(String) -> Failure {
    move |message| Failure::Here(message, at)
}

fn call_method(method: Method, target: &Value<'_>, args: &[Value<'_>]) -> Result<Value<'static>, String> {
    if target.is_null() {
        return Ok(Value::null());
    }
    let text_arg = |index: usize| {
        args.get(index)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("`{}` needs a string", method.name()))
    };
    let text = || {
        target
            .as_str()
            .ok_or_else(|| format!("`{}` works on strings, not {}", method.name(), target.kind()))
    };

    Ok(match method {
        Method::StartsWith => Value::bool(text()?.starts_with(text_arg(0)?)),
        Method::EndsWith => Value::bool(text()?.ends_with(text_arg(0)?)),
        Method::Includes => match target.as_json() {
            Some(Json::Array(items)) => {
                let needle = args.first().ok_or("`includes` needs a value")?;
                Value::bool(items.iter().any(|item| equals(&Value::Json(item), needle)))
            }
            _ => Value::bool(text()?.contains(text_arg(0)?)),
        },
        Method::Trim => Value::from(text()?.trim().to_owned()),
        Method::ToUpperCase => Value::from(text()?.to_uppercase()),
        Method::ToLowerCase => Value::from(text()?.to_lowercase()),
        Method::Split => {
            let separator = text_arg(0)?;
            Value::owned(Json::Array(
                text()?
                    .split(separator)
                    .map(|part| Json::String(part.to_owned()))
                    .collect(),
            ))
        }
        Method::Slice => {
            let bound = |index: usize, len: usize| {
                args.get(index).and_then(Value::as_i64).map(|at| {
                    let len = i64::try_from(len).unwrap_or(i64::MAX);
                    let at = if at < 0 { (len + at).max(0) } else { at.min(len) };
                    usize::try_from(at).unwrap_or_default()
                })
            };
            if let Some(Json::Array(items)) = target.as_json() {
                let start = bound(0, items.len()).unwrap_or(0);
                let end = bound(1, items.len()).unwrap_or(items.len()).max(start);
                return Ok(Value::owned(Json::Array(items[start..end].to_vec())));
            }
            let chars: Vec<char> = text()?.chars().collect();
            let start = bound(0, chars.len()).unwrap_or(0);
            let end = bound(1, chars.len()).unwrap_or(chars.len()).max(start);
            Value::from(chars[start..end].iter().collect::<String>())
        }
        Method::Join => {
            let Some(Json::Array(items)) = target.as_json() else {
                return Err(format!("`join` works on lists, not {}", target.kind()));
            };
            let separator = args.first().and_then(Value::as_str).unwrap_or(",");
            Value::from(join(items, separator))
        }
    })
}

pub(crate) fn join(items: &[Json], separator: &str) -> String {
    let mut text = String::new();
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            text.push_str(separator);
        }
        Value::borrowed(item).write(&mut text, false);
    }
    text
}

/// Writes a value into a quoted attribute, escaping safe markup too, since an attribute's
/// value is text and markup in it could close the quotes.
fn write_in_attribute(value: &Value<'_>, out: &mut String, escape: bool) {
    match value {
        Value::Safe(markup) if escape => crate::escape::escape_into(out, markup),
        value => value.write(out, escape),
    }
}
