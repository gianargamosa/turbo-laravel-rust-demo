use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("messages", |table| {
            table.id();
            table.foreign_id("chat_id").constrained().cascade_on_delete();
            table.string("role");
            table.text("content").default("");
            table.string("status").default("done");
            table.timestamps();
        })
        .await
}
