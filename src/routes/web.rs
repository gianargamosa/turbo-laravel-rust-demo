use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;
use laravel::routing::resource;

use crate::http::handlers::{attachments, chats, help, knowledge, posts, registrations, sessions, settings, welcome};
use crate::http::middleware::share_sidebar;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    resource!(posts);
    resource!(posts::comments).scope_bindings();

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
        route.get("/register", registrations::create);
        route.post("/register", registrations::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);
        route
            .get("/chats/{chat}/messages/{message}/reply", chats::replies::show)
            .scope_bindings();
        route.get("/attachments/{attachment}", attachments::show);

        route.middleware(share_sidebar).group(|route| {
            resource!(chats::{index, store, show, destroy});
            route.middleware(LimitUploads::megabytes(30)).group(|route| {
                resource!(chats::messages::{store}).scope_bindings();
            });
            route.middleware(LimitUploads::megabytes(25)).group(|route| {
                // By hand, so the parameter is `{knowledge_source}`, which binds a `KnowledgeSource`...
                route.get("/knowledge", knowledge::index);
                route.get("/knowledge/create", knowledge::create);
                route.post("/knowledge", knowledge::store);
                route.get("/knowledge/{knowledge_source}", knowledge::show);
                route.get("/knowledge/{knowledge_source}/edit", knowledge::edit);
                route.put("/knowledge/{knowledge_source}", knowledge::update);
                route.delete("/knowledge/{knowledge_source}", knowledge::destroy);
                route.post("/knowledge/{knowledge_source}/reindexes", knowledge::reindexes::store);
            });
            route.get("/settings", settings::show);
            route.get("/help", help::show);
        });
    });

    route.fallback(async || laravel::abort(404));
}
