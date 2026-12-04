use ai::Ai;
use app::models::{Channel, Chat, Message, Platform, Role, Status, User};
use app::services::meta::{Incoming, Webhook, split};
use hmac::{Hmac, KeyInit, Mac};
use laravel::auth::social;
use laravel::http::{Method, client};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::Sha256;

const SECRET: &str = "app-secret";

fn meta() -> Application {
    app::testing::configure()
        .with_envs([
            ("FACEBOOK_CLIENT_ID", "app-id"),
            ("FACEBOOK_CLIENT_SECRET", SECRET),
            ("META_VERIFY_TOKEN", "verify-me"),
        ])
        .create()
}

fn signature(body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
    mac.update(body.as_bytes());

    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

async fn deliver(app: &Application, payload: Value) -> TestResponse {
    let body = payload.to_string();

    app.post("/webhooks/meta")
        .header("content-type", "application/json")
        .header("x-hub-signature-256", signature(&body))
        .body(body)
        .await
}

fn messenger(page: &str, sender: &str, mid: &str, text: &str) -> Value {
    json!({
        "object": "page",
        "entry": [{
            "id": page,
            "messaging": [{
                "sender": { "id": sender },
                "recipient": { "id": page },
                "message": { "mid": mid, "text": text },
            }],
        }],
    })
}

async fn channel(user: &User, platform: Platform, external_id: &str) -> laravel::Result<Channel> {
    create!(Channel {
        user,
        platform,
        external_id,
        name: "Acme Support",
        token: "page-token",
    })
    .await
}

#[laravel::test(app = meta)]
async fn connecting_sends_people_to_facebook_for_the_messaging_permissions(app: Application) -> laravel::Result<()> {
    let social = social::fake();
    let user = User::factory().create().await?;

    app.get("/channels/create").acting_as(&user).await.assert_redirect();

    social.assert_redirected("facebook");

    Ok(())
}

#[laravel::test]
async fn connecting_needs_the_meta_app_to_be_set_up(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/channels/create")
        .acting_as(&user)
        .await
        .assert_redirect_to("/channels");

    Ok(())
}

#[laravel::test(app = meta)]
async fn facebook_connects_the_users_pages_instagram_accounts_and_whatsapp_numbers(
    app: Application,
) -> laravel::Result<()> {
    let _social = social::fake().with("facebook", social::User::fake("fb-1"));
    let http = client::fake()
        .with(
            "graph.facebook.com/*/oauth/access_token*",
            json!({ "access_token": "long-lived" }),
        )
        .with(
            "graph.facebook.com/*/me/accounts*",
            json!({ "data": [{
                "id": "page-1",
                "name": "Acme",
                "access_token": "page-token",
                "instagram_business_account": { "id": "ig-1", "username": "acme" },
            }] }),
        )
        .with(
            "graph.facebook.com/*/debug_token*",
            json!({ "data": { "granular_scopes": [
                { "scope": "whatsapp_business_management", "target_ids": ["waba-1"] },
            ] } }),
        )
        .with(
            "graph.facebook.com/*/waba-1/phone_numbers*",
            json!({ "data": [{ "id": "phone-1", "display_phone_number": "+1 555 0100", "verified_name": "Acme" }] }),
        )
        .with("graph.facebook.com/*/subscribed_apps*", json!({ "success": true }));
    let user = User::factory().create().await?;

    app.get("/auth/facebook/callback")
        .acting_as(&user)
        .await
        .assert_redirect_to("/channels");

    let channels = user.channels().order_by(Channel::id.asc()).get().await?;
    let found: Vec<_> = channels
        .iter()
        .map(|channel| {
            (
                channel.platform,
                channel.external_id.as_str(),
                channel.name.as_str(),
                channel.token.as_str(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (Platform::Messenger, "page-1", "Acme", "page-token"),
            (Platform::Instagram, "ig-1", "@acme", "page-token"),
            (Platform::Whatsapp, "phone-1", "Acme · +1 555 0100", "long-lived"),
        ]
    );
    http.assert_sent(|request| request.method() == Method::POST && request.url().contains("/page-1/subscribed_apps"));
    http.assert_sent(|request| request.method() == Method::POST && request.url().contains("/waba-1/subscribed_apps"));

    Ok(())
}

#[laravel::test(app = meta)]
async fn cancelling_on_facebook_connects_nothing(app: Application) -> laravel::Result<()> {
    let _social = social::fake().denied("facebook");
    let user = User::factory().create().await?;

    app.get("/auth/facebook/callback")
        .acting_as(&user)
        .await
        .assert_redirect_to("/channels");

    assert!(user.channels().get().await?.is_empty());

    Ok(())
}

#[laravel::test(app = meta)]
async fn the_webhook_answers_metas_challenge(app: Application) {
    app.get("/webhooks/meta?hub.mode=subscribe&hub.verify_token=verify-me&hub.challenge=1158201444")
        .await
        .assert_ok()
        .assert_see("1158201444");
    app.get("/webhooks/meta?hub.mode=subscribe&hub.verify_token=wrong&hub.challenge=1158201444")
        .await
        .assert_forbidden();
}

#[laravel::test(app = meta)]
async fn the_webhook_refuses_messages_meta_didnt_sign(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    channel(&owner, Platform::Messenger, "page-1").await?;

    app.post("/webhooks/meta")
        .header("content-type", "application/json")
        .header("x-hub-signature-256", "sha256=00")
        .body(messenger("page-1", "psid-1", "m_1", "Hi").to_string())
        .await
        .assert_forbidden();

    assert!(Chat::query().get().await?.is_empty());

    Ok(())
}

#[laravel::test(app = meta)]
async fn the_assistant_answers_messenger_conversations_on_messenger(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("Shipping is $4.99."));
    let http = client::fake();
    let owner = User::factory().create().await?;
    let channel = channel(&owner, Platform::Messenger, "page-1").await?;

    deliver(&app, messenger("page-1", "psid-1", "m_1", "How much is shipping?"))
        .await
        .assert_ok();

    let chat = Chat::first_where(Chat::channel_id.eq(channel.id)).await?.unwrap();
    assert_eq!(chat.user_id, owner.id);
    assert_eq!(chat.contact_id.as_deref(), Some("psid-1"));
    let messages = chat.messages().order_by(Message::id.asc()).get().await?;
    let conversation: Vec<_> = messages
        .iter()
        .map(|message| (message.role, message.content.as_str(), message.status))
        .collect();
    assert_eq!(
        conversation,
        [
            (Role::User, "How much is shipping?", Status::Done),
            (Role::Assistant, "Shipping is $4.99.", Status::Done),
        ]
    );
    ai.assert_prompted_count(1);
    http.assert_sent(|request| {
        request.url().ends_with("/me/messages")
            && request.has_header("authorization", "Bearer page-token")
            && request.data()["recipient"]["id"] == "psid-1"
            && request.data()["message"]["text"] == "Shipping is $4.99."
    });

    Ok(())
}

#[laravel::test(app = meta)]
async fn the_assistant_answers_whatsapp_conversations_from_the_number(app: Application) -> laravel::Result<()> {
    app.swap(Ai::fake().respond("We ship to the US, Canada, and the UK."));
    let http = client::fake();
    let owner = User::factory().create().await?;
    channel(&owner, Platform::Whatsapp, "phone-1").await?;

    deliver(
        &app,
        json!({
            "object": "whatsapp_business_account",
            "entry": [{
                "id": "waba-1",
                "changes": [{
                    "field": "messages",
                    "value": {
                        "metadata": { "phone_number_id": "phone-1" },
                        "messages": [{ "from": "15551234567", "id": "wamid.1", "type": "text", "text": { "body": "Do you ship to Mexico?" } }],
                    },
                }],
            }],
        }),
    )
    .await
    .assert_ok();

    http.assert_sent(|request| {
        request.url().ends_with("/phone-1/messages")
            && request.data()["to"] == "15551234567"
            && request.data()["text"]["body"] == "We ship to the US, Canada, and the UK."
    });

    Ok(())
}

#[laravel::test(app = meta)]
async fn a_message_meta_sends_again_is_answered_once(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake().respond("Hello!").respond("Hello again!"));
    let http = client::fake();
    let owner = User::factory().create().await?;
    channel(&owner, Platform::Messenger, "page-1").await?;

    deliver(&app, messenger("page-1", "psid-1", "m_1", "Hi"))
        .await
        .assert_ok();
    deliver(&app, messenger("page-1", "psid-1", "m_1", "Hi"))
        .await
        .assert_ok();

    ai.assert_prompted_count(1);
    http.assert_sent_count(1);
    assert_eq!(Message::query().count().await?, 2);

    Ok(())
}

#[laravel::test(app = meta)]
async fn messages_to_accounts_nobody_connected_are_ignored(app: Application) -> laravel::Result<()> {
    let ai = app.swap(Ai::fake());

    deliver(&app, messenger("page-9", "psid-1", "m_1", "Hi"))
        .await
        .assert_ok();

    ai.assert_nothing_prompted();
    assert!(Chat::query().get().await?.is_empty());

    Ok(())
}

#[laravel::test(app = meta)]
async fn a_channels_chat_cant_be_written_in_here(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let channel = channel(&owner, Platform::Instagram, "ig-1").await?;
    let chat = create!(Chat {
        user: &owner,
        channel_id: Some(channel.id),
        contact_id: Some("igsid-1"),
    })
    .await?;

    app.get(format!("/chats/{}", chat.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_see("The assistant answers this conversation on Instagram.");
    app.post(format!("/chats/{}/messages", chat.id))
        .acting_as(&owner)
        .form([("content", "Hi")])
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test(app = meta)]
async fn disconnecting_a_channel_deletes_its_conversations(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let channel = channel(&owner, Platform::Messenger, "page-1").await?;
    create!(Chat {
        user: &owner,
        channel_id: Some(channel.id),
        contact_id: Some("psid-1"),
    })
    .await?;

    app.delete(format!("/channels/{}", channel.id))
        .acting_as(&User::factory().create().await?)
        .await
        .assert_not_found();
    app.delete(format!("/channels/{}", channel.id))
        .acting_as(&owner)
        .await
        .assert_redirect_to("/channels");

    assert!(Channel::find(channel.id).await?.is_none());
    assert!(Chat::query().get().await?.is_empty());

    Ok(())
}

#[test]
fn incoming_leaves_out_echoes_and_messages_without_text() {
    let payload = json!({
        "object": "instagram",
        "entry": [{
            "id": "ig-1",
            "messaging": [
                { "sender": { "id": "igsid-1" }, "message": { "mid": "m_1", "text": "Hi" } },
                { "sender": { "id": "ig-1" }, "message": { "mid": "m_2", "text": "Hello!", "is_echo": true } },
                { "sender": { "id": "igsid-1" }, "message": { "mid": "m_3", "attachments": [] } },
            ],
        }],
    });

    assert_eq!(
        serde_json::from_value::<Webhook>(payload).unwrap().messages(),
        [Incoming {
            platform: Platform::Instagram,
            account_id: "ig-1".into(),
            contact_id: "igsid-1".into(),
            message_id: "m_1".into(),
            text: "Hi".into(),
        }]
    );
}

#[test]
fn long_replies_are_split_between_words() {
    assert_eq!(split("one two three", 8), ["one two", "three"]);
    assert_eq!(split("first\n\nsecond paragraph", 20), ["first", "second paragraph"]);
    assert_eq!(split("short", 100), ["short"]);
}
