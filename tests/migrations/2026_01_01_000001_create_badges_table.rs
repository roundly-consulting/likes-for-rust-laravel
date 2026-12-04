use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("badges", |table| {
            table.uuid("id").primary();
            table.timestamps();
        })
        .await
}
