pub mod password;
pub mod profile;

use laravel::prelude::*;
use laravel::view::View;

pub async fn show() -> View {
    view("settings.show", data! { section => "settings" })
}
