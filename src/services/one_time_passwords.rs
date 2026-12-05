//! Logging in with a one-time password sent by email. It works once, for ten minutes, and is
//! forgotten after five wrong guesses. Another can be sent a minute after the last.

use laravel::cache;
use laravel::hash;
use laravel::mail::{self, Mailable, Message};
use laravel::model::update;
use laravel::prelude::Session;
use laravel::str;
use laravel::time::{Span, Timestamp, ToSpan};
use laravel::view::{data, view};
use serde::{Deserialize, Serialize};

use crate::i18n::t;
use crate::models::User;

const LIFETIME_MINUTES: i64 = 10;
const RESEND_SECONDS: i64 = 60;
const GUESSES: i64 = 5;
const DIGITS: usize = 6;
const SESSION_KEY: &str = "one_time_password";

/// The email with a one-time password.
pub struct OneTimePasswordEmail {
    pub password: String,
}

impl Mailable for OneTimePasswordEmail {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new()
            .subject(t!(
                "auth.one_time_password.mail.subject",
                app = laravel::config().app.name
            ))
            .view(view(
                "mail.one_time_password",
                data! { password => &self.password, minutes => LIFETIME_MINUTES },
            )))
    }
}

/// A login waiting for its one-time password. It's kept in the session, so the email stays out of
/// URLs and pages.
#[derive(Debug, Serialize, Deserialize)]
pub struct PendingLogin {
    email: String,
    /// When the last one-time password was sent, in seconds since the Unix epoch.
    sent_at: i64,
}

impl PendingLogin {
    pub fn current(session: &Session) -> Option<Self> {
        session.get(SESSION_KEY)
    }

    /// How many seconds until another one-time password can be sent.
    pub fn resend_in(&self) -> i64 {
        (self.sent_at + RESEND_SECONDS - now()).max(0)
    }
}

/// Start logging in as `email` by sending it a one-time password, unless one went to it in the
/// last minute. An unknown email gets none but goes on the same way, so the form can't tell which
/// emails have accounts.
pub async fn send(session: &Session, email: &str) -> laravel::Result<()> {
    let sent = deliver(email).await?;
    let pending = PendingLogin::current(session).filter(|pending| pending.email == email && !sent);

    if pending.is_none() {
        let pending = PendingLogin {
            email: email.to_owned(),
            sent_at: now(),
        };
        session.put(SESSION_KEY, pending);
    }

    Ok(())
}

/// Send the pending login another one-time password, once a minute has passed.
pub async fn resend(session: &Session) -> laravel::Result<()> {
    match PendingLogin::current(session) {
        Some(pending) => send(session, &pending.email).await,
        None => Ok(()),
    }
}

/// The user the pending login is for, if `password` is its one-time password, using it up and
/// ending the pending login. A wrong one counts as a guess. Since the password reached the user's
/// inbox, their email counts as verified.
pub async fn redeem(session: &Session, password: &str) -> laravel::Result<Option<User>> {
    let Some(PendingLogin { email, .. }) = PendingLogin::current(session) else {
        return Ok(None);
    };
    let (key, guesses_key) = (key(&email), guesses_key(&email));
    let Some(hashed) = cache::get::<String>(&key).await? else {
        return Ok(None);
    };

    if !hash::check(password, &hashed).await {
        if cache::increment_or_add(&guesses_key, 1, lifetime()).await? >= GUESSES {
            cache::forget(&key).await?;
        }

        return Ok(None);
    }

    // Only the request that removes the password logs in with it.
    if cache::pull::<String>(&key).await?.is_none() {
        return Ok(None);
    }
    cache::forget(&guesses_key).await?;
    session.forget(SESSION_KEY);

    let Some(mut user) = User::query().filter(User::email.eq(&email)).first().await? else {
        return Ok(None);
    };
    if user.email_verified_at.is_none() {
        update!(user {
            email_verified_at: laravel::now()
        })
        .await?;
    }

    Ok(Some(user))
}

/// Email a new one-time password to the account with `email`, replacing any it was sent before,
/// saying whether the wait since the last one allowed it.
async fn deliver(email: &str) -> laravel::Result<bool> {
    if !cache::add(&cooldown_key(email), true, RESEND_SECONDS.seconds()).await? {
        return Ok(false);
    }

    if let Some(user) = User::query().filter(User::email.eq(email)).first().await? {
        let password = new_password();

        cache::put(&key(email), hash::make(&password).await?.as_str(), lifetime()).await?;
        cache::forget(&guesses_key(email)).await?;
        mail::to(&user).queue(OneTimePasswordEmail { password }).await?;
    }

    Ok(true)
}

/// Six random digits, each drawn evenly from the digits among random letters and digits.
fn new_password() -> String {
    std::iter::repeat_with(|| str::random(16))
        .flat_map(|chunk| chunk.chars().collect::<Vec<_>>())
        .filter(char::is_ascii_digit)
        .take(DIGITS)
        .collect()
}

fn now() -> i64 {
    Timestamp::now().as_second()
}

fn lifetime() -> Span {
    LIFETIME_MINUTES.minutes()
}

fn key(email: &str) -> String {
    format!("one_time_password:{email}")
}

fn guesses_key(email: &str) -> String {
    format!("one_time_password:guesses:{email}")
}

fn cooldown_key(email: &str) -> String {
    format!("one_time_password:cooldown:{email}")
}
