use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("chats", |table| {
            table.boolean("web").default(false);
        })
        .await?;

    tx.schema()
        .alter("messages", |table| {
            table.json("citations").default("[]");
        })
        .await
}
