# Laravel for Rust Application

This is a full-stack Laravel for Rust application with server-rendered nang templates styled with Tailwind (built by Vite) and Hotwire Turbo for SPA-style navigation, frames, and streams. The app does not use Inertia or React.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, auth, routing, and middleware.
- `src/routes/` — Route definitions (`web.rs`, `api.rs`, `channels.rs`).
- `src/http/handlers/` — Request handlers organized by resource.
- `src/http/middleware/` — Application middleware.
- Turbo comes from the `turbo-laravel-rust` crate (imported as `turbo`), registered with `turbo::TurboServiceProvider` in `src/app.rs`. It provides `TurboStream` responses and broadcasts, `dom_id`, request helpers, the `handle_turbo_requests` middleware, and `turbo::testing::TurboRequests`. Its README is the reference: https://github.com/gianargamosa/turbo-laravel-rust.
- `src/models/` — Database models and factories.
- `src/config/` — Application configuration structs.
- `src/console/` — Console commands.
- `src/events/` & `src/listeners/` — Application events and listeners.
- `database/migrations/` — SQL migrations.
- `resources/views/` — nang page templates (`layouts/app.html` is the shared layout; `errors/` holds error pages; `components/` holds `<x-name>` components; `vendor/<package>/` overrides a package's views).
- `src/views.rs` — The nang view engine and the helpers views can call (`route`, `csrf_field`, `method_field`, `old`, `error`, `session`, `vite`, `url`, `dom_id`, `t`, `icon`, `logo`, `markdown`).
- [nang](https://github.com/gianargamosa/nang) — The template engine, which `Cargo.toml` names by its git tag until it's on crates.io. Its README documents the syntax and its `tests/` show every directive, pipe, and builtin.
- Turbo elements are components: `<x-turbo.frame>`, `<x-turbo.stream-from>`, and `<x-turbo.refreshes-with>`.
- `locales/` — Translations, one YAML file per area and locale (`chats.en.yml`), loaded by `rust-i18n` at compile time. `src/i18n.rs` picks each request's locale from `Accept-Language` and provides `t!`.
- `resources/js/` — Plain JavaScript: `app.js` loads Turbo, Stimulus, and the Echo-backed `<turbo-echo-stream-source>` element; page behavior hooks into `turbo:load` rather than running once on script load.
- `resources/js/controllers/` — Stimulus controllers, registered automatically (`hello_world_controller.js` → `data-controller="hello-world"`). Create one with `laravel stimulus:make <name>`. Prefer a Stimulus controller over ad-hoc scripts for page behavior.
- `resources/js/tests/` — JavaScript tests (`npm test`, Vitest with happy-dom).
- `tests/` — Feature and direct component tests (`#[laravel::test]`).
- `packages/` — Gitignored local checkouts of `turbo-laravel-rust`, `laravel-ai-sdk`, and `nang`. `Cargo.toml` and `package.json` name the released versions; locally, `.cargo/config.local.toml` (gitignored) patches the crates to these paths, and `npm link --no-save ./packages/turbo-laravel-rust` links the JS (any `npm install` undoes it, so link again after one). Patching rewrites the crates' `Cargo.lock` entries as path dependencies; run `cargo update -p turbo-laravel-rust -p laravel-ai-sdk -p nang` without the patch before committing `Cargo.lock`.

## Commands

- Run tests: `cargo test` (filter by name, e.g. `cargo test posts`)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `cargo run -- <command>` if the `laravel` CLI is not installed
- Lint Rust: `cargo clippy --all-targets`
- Format Rust: `cargo fmt`
- Lint/format frontend: `npm run check` / `npm run check:fix`
- Build frontend assets: `npm run build`

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Render pages with `view("name", data! { ... })` and nang templates, not `inertia::render`, even where skill examples show Inertia. The framework's `views.md` still applies to rendering; its `templates.md` describes Jinja, which this app doesn't use.
- Write views in nang's syntax, which follows Blade's directives with JavaScript-style expressions:
  - Values: `{{ post.title }}` escapes; `{{ html | raw }}` doesn't; `{{ data | json }}` is safe inside `<script>`; `{{-- comment --}}`; `@{{ }}` or `@verbatim … @endverbatim` print braces as they are.
  - Control: `@if (a) … @elseif (b) … @else … @endif`, `@unless`, `@switch (x) @case ('a') … @default … @endswitch`, `@for (post of posts) … @empty … @endfor` with `loop.first`/`loop.last`/`loop.index`/`loop.count` and `@break`/`@continue (cond)`, and `@let name = expression` on its own line.
  - Layouts: `@extends ('layouts.app')` with `@block ('content') … @endblock` (`@parent` inside), `@include ('chats._message', { message })`, `@push ('js') … @endpush` / `@prepend` into `@stack ('js')`, and `@once … @endonce`.
  - Components: `<x-field name="email" :label="t('auth.fields.email.label')" required />` renders `components/field.html`. Start a component with `@props ({ name: null, type: 'text' })`; other attributes reach it as `attributes`, printed with `{{ attrs(attributes, { class: 'base classes' }) }}`, which merges `class` and `style`. Slots arrive as `slot` and `<x-slot:title>` as `title`.
  - Attributes: an attribute whose whole value is `{{ }}` drops out when `null` or `false` (`required="{{ required }}"`), and `class="{{ classes('btn', { active: on }) }}"` and `style="{{ styles(..) }}"` build lists conditionally.
  - Helpers take options as a trailing object: `error('email', { form: 'login' })`, `icon('x', { class: 'size-4' })`. A new helper goes in `register` in `src/views.rs`.
  - A package's views are Jinja, which nang can't render: override any one the app reaches at `resources/views/vendor/<package>/`. `tests/views.rs` checks that every view parses and every component exists.
- Use Turbo: redirect after successful form submissions (the middleware turns them into `303`s), return `TurboStream`/`turbo::streams([...])` when `turbo::wants_stream(&request)` for in-place updates, and broadcast live updates with `.broadcast_to_others(broadcast::private("..."))` on channels authorized in `src/routes/channels.rs`. Build DOM ids with `dom_id` (`message_1`, `new_message`).
- Put user-facing text in `locales/`, never inline: `t!("chats.flash.deleted")` or `t!("auth.flash.welcome", name = user.name)` in Rust, `{{ t('chats.form.placeholder') }}` in templates, and `{{ error('title') | t }}` for validation messages. A `.message(..)` in a `#[validate]` attribute takes a key, such as `"chats.errors.message_required"`, which the `t` pipe translates. Keep HTML out of translations; split a sentence around a link instead.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, auth pages, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
