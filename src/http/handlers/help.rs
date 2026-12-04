use laravel::prelude::*;
use laravel::view::View;

use crate::models::Chat;

pub async fn show() -> laravel::Result<View> {
    Ok(view(
        "help.show",
        data! { section => "help", starters => Chat::starters().await? },
    ))
}
