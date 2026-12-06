//! One row per actor + likeable + reaction type. A like is switched off and on through
//! `deleted_at`, so the unique index covers soft-deleted rows too: a re-like restores the old row
//! instead of inserting, and the database refuses a duplicate from a double-click or a retry.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("likes", |table| {
            // The table's own key (`LIKES_PRIMARY_KEY_TYPE`), chosen by the crate features.
            #[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
            table.id();
            #[cfg(feature = "ulid-ids")]
            table.ulid("id").primary();
            #[cfg(feature = "uuid-ids")]
            table.uuid("id").primary();
            // The actor and likeable keys (`LIKES_KEY_TYPE`), chosen by the crate features.
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            {
                table.morphs("actor");
                table.morphs("likeable");
            }
            #[cfg(feature = "uuid-keys")]
            {
                table.uuid_morphs("actor");
                table.uuid_morphs("likeable");
            }
            #[cfg(feature = "ulid-keys")]
            {
                table.ulid_morphs("actor");
                table.ulid_morphs("likeable");
            }
            // 64, not 255: the unique index spans two morph types plus this column, and at
            // varchar(255) it is over InnoDB's 3072-byte key limit under utf8mb4.
            table.string("type").length(64).default("like");
            table.timestamps();
            table.soft_deletes();
            table
                .unique(["actor_type", "actor_id", "likeable_type", "likeable_id", "type"])
                .name("likes_actor_likeable_type_unique");
        })
        .await
}
