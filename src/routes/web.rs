use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::{LimitUploads, Throttle};
use laravel::prelude::*;
use laravel::routing::resource;

use crate::http::handlers::auth::{email_verification, one_time_passwords, password_reset, registrations, sessions};
use crate::http::handlers::channels::callback;
use crate::http::handlers::onboarding::{name, role};
use crate::http::handlers::settings::{password, profile};
use crate::http::handlers::{
    attachments, blog, channels, chats, help, knowledge, locale, posts, privacy, settings, terms, welcome,
};
use crate::http::middleware::{require_onboarding, share_sidebar};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);
    resource!(privacy::{show}).single();
    resource!(terms::{show}).single();
    resource!(locale::{update}).single();
    route.get("/blog/{article}", blog::show);

    resource!(posts);
    resource!(posts::comments).scope_bindings();

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
        route.get("/register", registrations::create);
        route.post("/register", registrations::store);
        route.get("/forgot-password", password_reset::create);
        route.post("/forgot-password", password_reset::store);
        route.get("/reset-password/{token}", password_reset::edit);
        route.post("/reset-password", password_reset::update);
        route.get("/one-time-password", one_time_passwords::create);
        route.post("/one-time-password", one_time_passwords::store);
        route.get("/one-time-password/enter", one_time_passwords::edit);
        route.post("/one-time-password/enter", one_time_passwords::update);
        route.post("/one-time-password/resend", one_time_passwords::resends::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);
        route.get("/verify-email", email_verification::create);
        route
            .post("/verify-email", email_verification::store)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", email_verification::show)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));
    });

    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/onboarding/name", name::edit);
            route.put("/onboarding/name", name::update);
            route.get("/onboarding/role", role::edit);
            route.put("/onboarding/role", role::update);
        });

    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .middleware(require_onboarding)
        .group(|route| {
            resource!(chats::replies::{show})
                .single()
                .name("chats.messages.reply")
                .scope_bindings();
            resource!(attachments::{show});
            // Social login's default callback URL, which the Meta app is set up with...
            route.prefix("/auth/facebook").group(|route| {
                resource!(callback).single();
            });

            route.middleware(share_sidebar).group(|route| {
                resource!(chats::{index, store, show, destroy});
                resource!(chats::model::{update}).single().scope_bindings();
                route.middleware(LimitUploads::megabytes(30)).group(|route| {
                    resource!(chats::messages::{store}).scope_bindings();
                });
                route.middleware(LimitUploads::megabytes(25)).group(|route| {
                    // The parameter binds a `KnowledgeSource`, so it's named after it...
                    resource!(knowledge).parameters([("knowledge", "knowledge_source")]);
                    resource!(knowledge::reindexes::{store}).parameters([("knowledge", "knowledge_source")]);
                });
                resource!(channels::{index, create, destroy});
                resource!(settings::{show}).single();
                route.prefix("/settings").group(|route| {
                    resource!(password::{update}).single();
                    resource!(profile::{update}).single();
                });
                resource!(help::{show}).single();
            });
        });

    route.fallback(async || laravel::abort(404));
}
