use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("attachments", |table| {
            table.id();
            table.foreign_id("message_id").constrained().cascade_on_delete();
            table.string("name");
            table.string("path");
            table.string("mime_type");
            table.big_integer("size");
            table.timestamps();
        })
        .await
}
