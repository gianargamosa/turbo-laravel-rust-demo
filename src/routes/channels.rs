use laravel::broadcast::Channels;
use laravel::prelude::*;

use crate::knowledge;
use crate::models::User;

pub fn routes(channel: &mut Channels) {
    channel.private("example-channel", async || true);
    channel.private(knowledge::CHANNEL, knowledge_base);
    channel.private("users.{user}.chats", chats);
}

/// The knowledge base is shared, so anyone signed in may watch it change.
/// A user's own chats, which the sidebar of every page they have open follows.
async fn chats(Params(owner): Params<i64>, user: Authenticated<User>) -> bool {
    owner == user.id
}

async fn knowledge_base(_user: Authenticated<User>) -> bool {
    true
}
