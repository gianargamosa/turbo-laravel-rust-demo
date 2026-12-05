# stencil

A small, fast HTML template engine for Rust, with Blade's directives and JavaScript-style
expressions. It renders `serde_json` data in place, escapes by default, and reports errors with
the template, line, and column.

```html
@extends ('layouts.app')

@block ('content')
    <h1>{{ t('posts.title') }}</h1>

    @for (post of posts)
        <x-post-card :post="post" class="{{ loop.first ? 'mt-0' : 'mt-4' }}" />
    @empty
        <p>{{ t('posts.empty') }}</p>
    @endfor
@endblock
```

- [Using it from Rust](#using-it-from-rust)
- [Printing values](#printing-values)
- [Expressions](#expressions)
- [Control flow](#control-flow)
- [Layouts, includes, and stacks](#layouts-includes-and-stacks)
- [Components](#components)
- [Attributes](#attributes)
- [Builtins](#builtins)
- [Whitespace](#whitespace)
- [Coming from Blade](#coming-from-blade)

## Using it from Rust

```rust
use serde_json::json;
use stencil::{Environment, Value};

let mut environment = Environment::new();
environment.add_function("shout", |args| {
    let text = args.first().and_then(Value::as_str).unwrap_or_default();
    Ok(Value::from(format!("{text}!")))
});

let template = environment.parse("greeting", "<p>{{ name | shout }}</p>")?;
let data = json!({ "name": "Ann" });
let html = environment.render(&template, &[data.as_object().unwrap()])?;
assert_eq!(html, "<p>Ann!</p>");
```

- `Environment::parse` checks the whole template, including that every function and pipe it
  calls exists, so a typo fails when the template is parsed rather than when it renders.
- `render` takes a list of data maps, searched from the last to the first, so request data can
  sit on top of shared data without merging them.
- `render_text` renders without escaping, for plain-text email bodies.
- `render_with` takes `Options`:
  - `loader`: a `Loader` that finds the templates this one names (`@extends`, `@include`, and
    `<x-…>` components). Without one, those fail to render.
  - `block`: render only one `@block`, from the most derived template that defines it. This is
    how a Turbo stream or frame renders part of a page.
  - `escape`: `true` by default.
  - `values`: values that win over the data's, such as pre-rendered markup made with
    `Value::safe(..)`, which prints unescaped.
  - `max_output`: the most bytes a render may write before it fails.
- A function gets its arguments as `&[Value]` and returns a `Value` or an error message. A
  function that returns `Value::safe(html)` prints unescaped. Every function also works as a
  pipe: `value | name:arg1:arg2` calls `name(value, arg1, arg2)`.

## Printing values

| Syntax | Prints |
| --- | --- |
| `{{ user.name }}` | The value, HTML-escaped. `null` prints nothing. |
| `{{ html \| raw }}` | The value unescaped. Only use it for markup you trust. |
| `{{ data \| json }}` | JSON that is safe inside `<script>` and inside attributes. |
| `{{-- a note --}}` | Nothing: a comment. |
| `@{{ name }}` | `{{ name }}` as text, for client-side templates. |
| `@@if` | `@if` as text. |
| `@verbatim … @endverbatim` | Everything inside as text, `{{ }}` and `@` included. |

Inside a quoted attribute, even `raw` and other safe markup is escaped, so a value can't close
the quotes.

## Expressions

Expressions read like JavaScript.

- Literals: `'text'`, `"text"`, `42`, `1.5`, `true`, `false`, `null` (`undefined` is `null`
  too), lists `[1, 2]`, and objects `{ id: 1, 'data-x': 'y', name }` (`{ name }` is
  `{ name: name }`).
- Members: `user.name`, `user['first-name']`, `items[0]`. Anything missing is `null`, so
  `a.b.c` never fails. `?.` is the same as `.`.
- Operators, from loosest to tightest: `??`, `||`, `&&`, `==` `!=`, `<` `<=` `>` `>=`, `+` `-`,
  `*` `/` `%`, then `!` and unary `-`. `===` and `!==` are `==` and `!=`. `+` joins strings when
  either side is a string. `a ? b : c` is a conditional, and `|` (a pipe) binds loosest of all.
- Truthiness: `null`, `false`, `0`, `''`, `[]`, and `{}` are false. Everything else is true.
- Methods on strings and lists: `startsWith`, `endsWith`, `includes`, `trim`, `toUpperCase`,
  `toLowerCase`, `split`, `join`, and `slice`. `.length` works on both.
- Calls and pipes: `truncate(post.body, 100)` and `post.body | truncate:100` are the same.

## Control flow

```html
@if (user.admin)
    …
@elseif (user.editor)      {{-- `@else if` works too --}}
    …
@else
    …
@endif

@unless (user.verified) … @else … @endunless

@switch (post.status)
    @case ('draft', 'review')
        <span>Not published</span>
    @case ('published')
        <span>Live</span>
    @default
        <span>Unknown</span>
@endswitch
```

A `@case` takes one or more values, and cases never fall through, so there's no `@break`.

```html
@for (post of posts)
    @continue (post.hidden)
    <li class="{{ loop.odd ? 'bg-muted' : '' }}">{{ loop.number }}. {{ post.title }}</li>
    @break (loop.number == 10)
@empty
    <li>No posts.</li>
@endfor

@for (key, value of settings) … @endfor     {{-- an object's entries, or a list's indexes --}}
@for (n of range(1, 6)) … @endfor           {{-- 1 to 5 --}}
```

Inside a loop, `loop` has `index` (from 0), `number` (from 1), `count`, `remaining`, `first`,
`last`, `even`, and `odd`. `@break` and `@continue` take an optional condition.

`@let name = expression` sets a variable until the end of the block it's in. It takes the rest of
its line, with no parentheses:

```html
@let url = route('posts::show', post)
<a href="{{ url }}">{{ post.title }}</a>
```

## Layouts, includes, and stacks

```html
{{-- layouts/app.html --}}
<html>
<head>
    <title>@block ('title')My app@endblock</title>
    @stack ('head')
</head>
<body>@block ('content')@endblock</body>
</html>

{{-- posts/show.html --}}
@extends ('layouts.app')

@block ('title')@parent: {{ post.title }}@endblock

@block ('content')
    @include ('posts._post')
    @include ('posts._comments', { comments: post.comments })
@endblock
```

- A template that `@extends` another holds only `@block`s at its top level. A block's body in
  the layout is its default content, and `@parent` inside an override prints it.
- `@include ('name')` renders another template, which sees everything this one sees, including
  `@let` variables and loop variables. An object adds more: `@include ('name', { post })`.
- `@push ('name') … @endpush` adds to the stack `name`, and `@prepend ('name') … @endprepend`
  puts content before it. `@stack ('name')` prints the stack wherever it is, even above the
  pushes on the page.
- `@once … @endonce` renders its body the first time the render reaches it, and never again,
  even from another component or loop pass. Wrap a `@push` in it to add a script once:

  ```html
  @once
      @push ('scripts')<script src="/chart.js"></script>@endpush
  @endonce
  ```

## Components

`<x-name>` renders `components.name` (for a file loader, `components/name.html`). Dots go into
folders: `<x-mail.button>` renders `components.mail.button`.

```html
{{-- the page --}}
<x-alert type="error" :dismissible="true" data-controller="alert" class="mb-4">
    <x-slot:title>Server error</x-slot:title>
    Something went wrong.
</x-alert>

{{-- components/alert.html --}}
@props ({ type: 'info', dismissible: false, title: null })
<div{{ attrs(attributes, { role: 'alert', class: 'alert alert-' + type }) }}>
    @if (title)<h2>{{ title }}</h2>@endif
    {{ slot }}
    @if (dismissible)<button data-action="alert#close">×</button>@endif
</div>
```

That renders, apart from blank lines (inline `@if`s and the slot keep their lines' whitespace):

```html
<div role="alert" class="alert alert-error mb-4" data-controller="alert">
    <h2>Server error</h2>
    Something went wrong.
</div>
```

- An attribute is text (`type="error"`, which may hold `{{ }}`), an expression with a `:`
  prefix (`:dismissible="true"`, `:post="post"`), or a bare flag (`required`, which is `true`).
- `@props ({ name: default, … })` goes at the top of a component. Each prop becomes a variable,
  set from its attribute or its default. `@props (['title', 'type'])` declares props whose
  default is `null`.
- Every attribute that isn't a prop is in `attributes`. Print them with `{{ attrs(attributes) }}`.
  Pass defaults as an object to merge them: the default `class` and `style` go before the given
  ones, and any other given attribute replaces its default. Names after the object leave
  attributes out: `attrs(attributes, { class: 'btn' }, 'id')`.
- A component without `@props` gets every attribute as a variable too.
- The body is `slot`. `<x-slot:title>` (or `<x-slot name="title">`) directly inside the tag
  becomes the variable `title`. Slots are safe markup, and an empty one is false.
- A component sees the data of the page around it, but not its `@let` variables or loop
  variables. Pass those as attributes.

## Attributes

An attribute whose whole value is one `{{ }}` follows HTML's boolean rules:

```html
<input required="{{ field.required }}" value="{{ old_value }}" aria-busy="{{ loading }}">
```

- `null` leaves the attribute out.
- `true` prints the bare attribute (`required`), and `false` leaves it out, except for `aria-`
  and `data-` attributes, which print `"true"` and `"false"`.
- So there's no `@checked`, `@disabled`, or `@required`: write `checked="{{ on }}"`.

Directives aren't read inside a tag or in `<script>` and `<style>`, so `class="@container"` and
CSS's `@media` stay as they are. Decide an attribute with an expression instead of `@if`.

`classes(..)` and `styles(..)` build lists from strings, lists, and objects whose keys are kept
when their values are true:

```html
<a class="{{ classes('tab', { 'tab-active': active, 'opacity-50': disabled }) }}"
   style="{{ styles('color: ' + color, { 'display: none': hidden }) }}">
```

## Builtins

| Name | Does |
| --- | --- |
| `raw` | Prints a value unescaped. |
| `json` | Prints JSON that's safe in `<script>` and attributes. |
| `upper`, `lower`, `trim` | Change a string. |
| `length` | Characters in a string, items in a list, or keys in an object. |
| `first`, `last` | The first or last item or character. |
| `join:', '` | Joins a list. |
| `round:2` | Rounds a number to 0 or more decimals. |
| `truncate:100:'…'` | Cuts a string to a number of characters, then adds the ending. |
| `number:2:'.':','` | Formats a number with decimals, a decimal point, and a thousands separator. |
| `filesize` | Bytes as `1.5 MB`. |
| `date:'%b %d, %Y'` | Formats a date, with `strftime`-style codes. |
| `ago` | A date as `3 minutes ago`. |
| `where:'status':'done'` | The list's items whose key equals the value, or one of a list of values. |
| `range(start, end)` | The numbers from `start` up to `end`, not including it. |
| `attrs(object, defaults?, ..except)` | An object as HTML attributes. See [Components](#components). |
| `classes(..)`, `styles(..)` | Class and style lists. See [Attributes](#attributes). |

An application adds its own with `Environment::add_function`, such as `t` for translations or
`route` for URLs.

## Whitespace

- A directive or comment alone on its line takes the whole line with it, so control flow leaves
  no blank lines behind.
- `{{-` trims the whitespace before a value and `-}}` the whitespace after it:
  `<p>{{- name -}}</p>`.
- An `@` right after a letter, digit, or `_` is text, as in `me@example.com`. So write
  `</b>@endif` or `text @endif`, not `text@endif`.

## Coming from Blade

| Blade | stencil |
| --- | --- |
| `{{ $user->name }}` | `{{ user.name }}` |
| `{!! $html !!}` | `{{ html \| raw }}` |
| `@foreach ($posts as $post)` | `@for (post of posts)` |
| `@foreach ($map as $key => $value)` | `@for (key, value of map)` |
| `@forelse … @empty … @endforelse` | `@for … @empty … @endfor` |
| `$loop->iteration` | `loop.number` |
| `@php $x = 1; @endphp` | `@let x = 1` |
| `@isset($x)`, `@empty($x)` | `@if (x != null)`, `@if (!x)` |
| `@section('x') … @endsection`, `@yield('x')` | `@block ('x') … @endblock` in both places |
| `@class([...])`, `@style([...])` | `class="{{ classes(..) }}"`, `style="{{ styles(..) }}"` |
| `@checked($on)`, `@disabled($off)` | `checked="{{ on }}"`, `disabled="{{ off }}"` |
| `@json($data)`, `Js::from($data)` | `{{ data \| json }}` |
| `{{ $attributes->merge(['class' => 'btn']) }}` | `{{ attrs(attributes, { class: 'btn' }) }}` |
| `@props(['type' => 'info', 'title'])` | `@props ({ type: 'info', title: null })` |
| `$slot`, `<x-slot:title>` | `slot`, `<x-slot:title>` |
| `@once`, `@push`, `@prepend`, `@stack`, `@verbatim` | The same. |
| `@component`/`@slot`, `@includeIf`, `@includeWhen`, `@each`, `@aware`, `<x-dynamic-component>`, `loop.depth`, `loop.parent` | Not supported. |

## Editor support

`editors/vscode` has a VS Code grammar for `.html` files written with stencil.
