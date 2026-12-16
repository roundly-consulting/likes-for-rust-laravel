use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("badges", |table| {
            table.uuid("id").primary();
            table.timestamps();
        })
        .await
}
