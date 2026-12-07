use laravel::cookie::Cookie;
use laravel::prelude::*;

#[laravel::input]
#[validate(anyone)]
pub struct LocaleChoice {
    #[validate(required, one_of("en", "ko"))]
    pub locale: String,
}

/// Keep the language picked in the switcher, over the browser's own.
pub async fn update(Valid(choice): Valid<LocaleChoice>) -> Redirect {
    Redirect::back().with_cookie(Cookie::new(crate::i18n::COOKIE, choice.locale).forever())
}
