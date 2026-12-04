use laravel::db::AnyTransaction;

/// Facebook Pages, Instagram accounts, and WhatsApp numbers people connect, whose conversations
/// become chats the assistant answers.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("channels", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("platform");
            table.string("external_id");
            table.string("name");
            table.text("token");
            table.timestamps();

            table.unique(["platform", "external_id"]);
        })
        .await?;

    tx.schema()
        .alter("chats", |table| {
            table.foreign_id("channel_id").nullable().constrained().cascade_on_delete();
            table.string("contact_id").nullable();

            table.unique(["channel_id", "contact_id"]);
        })
        .await?;

    tx.schema()
        .alter("messages", |table| {
            table.string("external_id").nullable().unique();
        })
        .await
}
