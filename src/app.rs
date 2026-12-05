use laravel::foundation::ApplicationBuilder;
use laravel::{Application, model};

use crate::http::forms;
use crate::http::middleware::example_middleware;
use crate::models::User;
use crate::routes;
use crate::services::meta::MetaConfig;
use crate::social::Facebook;
use crate::{i18n, icons, logos, markdown};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|app| {
            app.social()
                .extend("facebook", |config| Facebook::new(config.section::<MetaConfig>()));
        })
        .with_providers(|providers| {
            providers.add(turbo::TurboServiceProvider);
            providers.add(ai::AiServiceProvider);
        })
        .with_views(|views, _| {
            views.minijinja(|environment| {
                environment.add_function("icon", icons::icon);
                environment.add_function("logo", logos::logo);
                environment.add_function("t", i18n::template_function);
                environment.add_filter("t", i18n::template_filter);
                environment.add_filter("markdown", markdown::filter);
            });
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .routes(routes::webhooks::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_errors(|errors, _| {
            forms::InvalidForm::render_with(errors);
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(i18n::set_locale);
                web.append(example_middleware);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
