//! One-time messages, such as "Post deleted.", shown as toasts at the bottom right of the page.
//!
//! After a redirect, flash the message with `Redirect::with(flash::NOTICE, ..)`, and the layout shows
//! it on the page Turbo goes to next. A Turbo Stream response doesn't navigate anywhere, so it adds
//! the toast itself with [`notice`] or [`alert`].

use laravel::prelude::*;
use turbo::TurboStream;

/// The session key for news of something that worked.
pub const NOTICE: &str = "notice";
/// The session key for news of something that didn't.
pub const ALERT: &str = "alert";

/// A Turbo Stream that shows `message` as a notice.
pub fn notice(message: impl Into<String>) -> TurboStream {
    toast(data! { notice => message.into() })
}

/// A Turbo Stream that shows `message` as an alert.
pub fn alert(message: impl Into<String>) -> TurboStream {
    toast(data! { alert => message.into() })
}

fn toast(data: impl laravel::view::IntoViewData) -> TurboStream {
    TurboStream::append("flash").view("layouts._flash", data)
}
