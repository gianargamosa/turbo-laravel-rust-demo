use laravel::prelude::*;
use laravel::routing::resource;

use crate::http::handlers::{posts, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    resource!(posts);
    resource!(posts::comments).scope_bindings();

    route.fallback(async || laravel::abort(404));
}
