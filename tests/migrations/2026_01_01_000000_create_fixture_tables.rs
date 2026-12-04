use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("actors", |table| {
            table.id();
            table.string("name").default("actor");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("posts", |table| {
            table.id();
            table.string("title").default("post");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("comments", |table| {
            table.id();
            table.string("body").default("comment");
            table.timestamps();
        })
        .await
}
