//! Forms that Turbo submits.
//!
//! Turbo shows the response to a form submission in place only when it has an error status. So
//! instead of the framework's usual redirect back, an invalid form is answered with its page again,
//! showing the errors and what the user typed, with a `422`.

use std::fmt;
use std::sync::Mutex;

use laravel::errors::{Errors, Status};
use laravel::prelude::*;
use laravel::validation::{ValidatesRequest, ValidationError};
use laravel::view::View;
use serde::de::DeserializeOwned;

/// Validate the request as a `T`, or fail with `page` rendered again for the invalid form. `page`
/// is built only when the form is invalid.
pub async fn validate<T>(request: &Request, page: impl AsyncFnOnce() -> laravel::Result<View>) -> laravel::Result<T>
where
    T: DeserializeOwned + ValidatesRequest + Send,
{
    match request.validate::<T>().await {
        Ok(form) => Ok(form),
        Err(ValidationError::Invalid(errors)) => {
            let response = page()
                .await?
                .with_errors(&errors)
                .with_input(request)
                .with_status(StatusCode::UNPROCESSABLE_ENTITY)
                .into_response();

            Err(InvalidForm(Mutex::new(Some(response))).into())
        }
        Err(ValidationError::Failed(error)) => Err(error),
    }
}

/// A form that failed validation, carrying the page to answer with, like Laravel PHP's
/// `HttpResponseException`. Its `422` status makes it an expected outcome, so it isn't reported.
#[derive(thiserror::Error, Status)]
#[error("the form is invalid")]
#[status(422)]
pub struct InvalidForm(Mutex<Option<Response>>);

impl InvalidForm {
    /// Send each invalid form's page as its response. Register in `with_errors`.
    pub fn render_with(errors: &mut Errors) {
        errors.render(|error: &InvalidForm, _request, _status| {
            error.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take()
        });
    }
}

impl fmt::Debug for InvalidForm {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("InvalidForm")
    }
}
