# turbo-laravel-rust demo

A small posts-and-comments app showing [turbo-laravel-rust](https://github.com/gianargamosa/turbo-laravel-rust), Hotwire Turbo for [Laravel for Rust](https://laravel.com/rust), in a real application.

Everything is server-rendered from Jinja templates. Turbo still makes the app feel like a single-page app:

- **Turbo Drive:** links and forms navigate without full page loads.
- **Inline create and edit:** posts are created and edited in place, inside Turbo Frames.
- **Comments without reloads:** adding or deleting a comment updates the page with Turbo Streams.
- **Live updates:** posts and comments appear and disappear in every other open browser, broadcast over Laravel Reverb.
- **Validation in place:** invalid forms re-render inside their frame with a `422` status.

There's no React, no Inertia, and no client-side state. The only JavaScript is Turbo, Echo, and the [turbo-laravel-rust companion](https://github.com/gianargamosa/turbo-laravel-rust#3-install-the-javascript).

## Requirements

- Rust 1.99 or newer
- Node 24 and npm
- PostgreSQL

## Getting started

```shell
git clone https://github.com/gianargamosa/turbo-laravel-rust-demo.git
cd turbo-laravel-rust-demo

cp .env.example .env
npm install
```

The commands below use the `laravel` CLI. Without it, run `cargo run -- <command>` instead, for example `cargo run -- migrate`.

1. **Create the database and an application key.** Set `DATABASE_URL` in `.env` to your PostgreSQL database, then run:

    ```shell
    laravel key:generate
    laravel migrate
    laravel db:seed   # five sample posts
    ```

2. **Turn on live updates.** Point broadcasting at Reverb and give it credentials in `.env`. Any values work locally:

    ```ini
    BROADCAST_CONNECTION=reverb
    REVERB_APP_ID=demo
    REVERB_APP_KEY=demo-key
    REVERB_APP_SECRET=demo-secret
    ```

    You can skip this step. Everything except live updates still works with `BROADCAST_CONNECTION=log`.

3. **Start everything:**

    ```shell
    npm run dev
    ```

    This runs the app server, a queue worker, Reverb, and Vite together, and restarts the server when you change Rust code.

4. **Open http://localhost:8000/posts.**
    - Create, edit, and comment on posts.
    - Open the same page in a second window to watch the changes appear live.

## Where to look

| Feature | Files |
| --- | --- |
| Registering Turbo | `src/app.rs` (`turbo::TurboServiceProvider`), `resources/js/app.js` |
| Echo setup for Reverb | `resources/js/echo.js` (note `withoutInterceptors: true`) |
| Layout for Turbo and frame requests | `resources/views/layouts/app.html` |
| Inline create and edit with frames | `src/http/handlers/posts.rs`, `resources/views/posts/_post.html`, `resources/views/posts/index.html` |
| Comments with streams | `src/http/handlers/posts/comments.rs`, `resources/views/posts/comments/` |
| Live updates | `src/listeners/mod.rs`, `turbo.stream_from(...)` in `resources/views/posts/show.html` |
| Routes | `src/routes/web.rs` (`resource!(posts::comments).scope_bindings()`) |
| Tests | `tests/posts.rs`, `tests/post_comments.rs` |

For a walkthrough of the same code, see the [example in the turbo-laravel-rust README](https://github.com/gianargamosa/turbo-laravel-rust#example-posts-with-live-comments).

## Running the tests

The tests need a PostgreSQL database, read from `DATABASE_URL`:

```shell
cargo test
cargo clippy --all-targets
npm run check
```

The feature tests send requests the way Turbo does, with `.turbo()` and `.in_turbo_frame(...)` from `turbo::testing::TurboRequests`, and check the stream markup and the broadcasts.

## This is a demo

The app is deliberately minimal, so the Turbo parts stay easy to read. It has no authentication: anyone can edit or delete any post or comment, and live updates use public channels. Add authentication and authorize private channels in `src/routes/channels.rs` before building something real on it.

## License

MIT. See [LICENSE.md](LICENSE.md). This app started from the Laravel for Rust application skeleton.
