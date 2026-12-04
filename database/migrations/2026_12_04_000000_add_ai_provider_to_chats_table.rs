use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("chats", |table| {
            table.string("ai_provider").nullable();
        })
        .await
}
