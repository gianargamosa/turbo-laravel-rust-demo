//! The routes views link to by name, as in `route('posts::show', post)`. As in the framework,
//! a name is the end of its handler's path, so `comments::store` names
//! `posts::comments::store` while no other handler's path ends that way. The framework resolves
//! names only for its own view engine, so the app lists the handlers its views use, and a renamed
//! handler fails to compile here.

use laravel::routing::RouteHandler;
use laravel::url::RouteParam;
use serde_json::Value as Json;

use crate::http::handlers::auth::{email_verification, one_time_passwords, password_reset, registrations, sessions};
use crate::http::handlers::onboarding::name;
use crate::http::handlers::settings::{password, profile};
use crate::http::handlers::{
    attachments, blog, channels, chats, help, knowledge, locale, posts, privacy, settings, terms,
};

macro_rules! named {
    ($($name:literal => $handler:path),* $(,)?) => {
        /// Every listed name, each the handler's path below `handlers`.
        pub const NAMES: &[&str] = &[$($name),*];

        /// The URL of the route named `name`, with `params` filling its placeholders in order.
        /// Returns `None` for a name that isn't listed.
        pub fn url(name: &str, params: Vec<Param>) -> Option<laravel::Result<String>> {
            let name = match resolve(name) {
                Ok(name) => name,
                Err(Some(error)) => return Some(Err(error)),
                Err(None) => return None,
            };
            Some(match name {
                $($name => build($handler, params),)*
                _ => return None,
            })
        }
    };
}

named! {
    "attachments::show" => attachments::show,
    "blog::show" => blog::show,
    "channels::index" => channels::index,
    "channels::create" => channels::create,
    "channels::destroy" => channels::destroy,
    "chats::index" => chats::index,
    "chats::store" => chats::store,
    "chats::show" => chats::show,
    "chats::destroy" => chats::destroy,
    "chats::messages::store" => chats::messages::store,
    "chats::model::update" => chats::model::update,
    "chats::replies::show" => chats::replies::show,
    "email_verification::store" => email_verification::store,
    "help::show" => help::show,
    "knowledge::index" => knowledge::index,
    "knowledge::create" => knowledge::create,
    "knowledge::store" => knowledge::store,
    "knowledge::show" => knowledge::show,
    "knowledge::edit" => knowledge::edit,
    "knowledge::update" => knowledge::update,
    "knowledge::destroy" => knowledge::destroy,
    "knowledge::reindexes::store" => knowledge::reindexes::store,
    "locale::update" => locale::update,
    "name::edit" => name::edit,
    "one_time_passwords::create" => one_time_passwords::create,
    "one_time_passwords::store" => one_time_passwords::store,
    "one_time_passwords::update" => one_time_passwords::update,
    "password::update" => password::update,
    "password_reset::create" => password_reset::create,
    "password_reset::store" => password_reset::store,
    "password_reset::update" => password_reset::update,
    "posts::index" => posts::index,
    "posts::create" => posts::create,
    "posts::store" => posts::store,
    "posts::show" => posts::show,
    "posts::edit" => posts::edit,
    "posts::update" => posts::update,
    "posts::destroy" => posts::destroy,
    "posts::comments::store" => posts::comments::store,
    "posts::comments::destroy" => posts::comments::destroy,
    "privacy::show" => privacy::show,
    "profile::update" => profile::update,
    "registrations::create" => registrations::create,
    "registrations::store" => registrations::store,
    "resends::store" => one_time_passwords::resends::store,
    "sessions::create" => sessions::create,
    "sessions::store" => sessions::store,
    "sessions::destroy" => sessions::destroy,
    "settings::show" => settings::show,
    "terms::show" => terms::show,
}

/// The listed name that `name` ends, or an error when it ends more than one.
fn resolve(name: &str) -> Result<&'static str, Option<laravel::Error>> {
    if let Some(exact) = NAMES.iter().find(|listed| **listed == name) {
        return Ok(exact);
    }
    let mut matches = NAMES
        .iter()
        .filter(|listed| listed.strip_suffix(name).is_some_and(|rest| rest.ends_with("::")));
    match (matches.next(), matches.next()) {
        (Some(only), None) => Ok(only),
        (None, _) => Err(None),
        (Some(first), Some(second)) => Err(Some(laravel::Error::msg(format!(
            "the route name `{name}` is ambiguous: it could be `{first}` or `{second}`"
        )))),
    }
}

/// A route parameter from a view: a string, a number, or a record, which fills a placeholder
/// with its `id`.
#[derive(Debug, Clone)]
pub struct Param(pub Json);

impl RouteParam for Param {
    fn to_route_param(&self) -> String {
        match &self.0 {
            Json::String(text) => text.clone(),
            Json::Object(record) => record
                .get("id")
                .map(|id| Param(id.clone()).to_route_param())
                .unwrap_or_default(),
            other => other.to_string(),
        }
    }
}

fn build<H: RouteHandler<T>, T>(handler: H, params: Vec<Param>) -> laravel::Result<String> {
    let mut params = params.into_iter();
    match (params.next(), params.next(), params.next()) {
        (None, ..) => laravel::url::route(handler, ()),
        (Some(first), None, _) => laravel::url::route(handler, first),
        (Some(first), Some(second), None) => laravel::url::route(handler, (first, second)),
        _ => Err(laravel::Error::msg("a route from a view takes at most two parameters")),
    }
}
