use laravel::db::{Condition, col};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::keys::{self, HostKey};

#[cfg(all(feature = "ulid-ids", feature = "uuid-ids"))]
compile_error!("enable one of the `ulid-ids` and `uuid-ids` features, not both");

/// The likes table's own key: an auto-incrementing integer, or a ULID / version 7 UUID with the
/// `ulid-ids` / `uuid-ids` feature (`LIKES_PRIMARY_KEY_TYPE`). Both string keys are time-ordered,
/// so ordering by key stays oldest first.
#[cfg(not(any(feature = "ulid-ids", feature = "uuid-ids")))]
pub type LikeId = i64;
/// The likes table's own key (the `ulid-ids` feature), bound and stored lower case as PHP's
/// `HasUlids` writes it.
#[cfg(feature = "ulid-ids")]
pub type LikeId = package_toolkit_for_rust_laravel::ulid::LowerUlid;
/// The likes table's own key (the `uuid-ids` feature).
#[cfg(feature = "uuid-ids")]
pub type LikeId = laravel::str::Uuid;

/// One actor's reaction of one type on one likeable (`likes`). A like is switched off by
/// stamping `deleted_at` and back on by clearing it, so the row (and its key) survives a
/// re-like. `Like::query()` sees every row; [`Like::active`] is the live-rows filter.
#[model]
pub struct Like {
    /// The key.
    pub id: LikeId,
    /// The actor's morph name.
    pub actor_type: String,
    /// The actor's key: an integer, or a UUID / ULID with the `uuid-keys` / `ulid-keys` feature.
    pub actor_id: HostKey,
    /// The likeable's morph name.
    pub likeable_type: String,
    /// The likeable's key: an integer, or a UUID / ULID with the `uuid-keys` / `ulid-keys` feature.
    pub likeable_id: HostKey,
    /// The reaction type (the `type` column).
    #[column("type")]
    #[serde(rename = "type")]
    pub reaction: String,
    /// When the row was created.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
    /// When the like was removed; `None` while it is active.
    pub deleted_at: Option<Timestamp>,
}

impl Like {
    /// The live rows: `deleted_at IS NULL` (the PHP `SoftDeletes` scope).
    pub fn active() -> Condition {
        col("likes.deleted_at").is_null()
    }

    /// The removed rows only (the PHP `onlyTrashed()`).
    pub fn only_trashed() -> Condition {
        col("likes.deleted_at").is_not_null()
    }

    /// Whether the like was removed.
    pub fn trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Who reacted.
    pub fn actor(&self) -> ModelRef {
        ModelRef::new(self.actor_type.clone(), keys::to_ref(&self.actor_id))
    }

    /// What was reacted to.
    pub fn likeable(&self) -> ModelRef {
        ModelRef::new(self.likeable_type.clone(), keys::to_ref(&self.likeable_id))
    }
}

/// Builds likes: a random actor and likeable, the `like` reaction.
#[factory(Like)]
pub struct LikeFactory;

impl LikeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Like> {
        create!(Like {
            actor_type: "actor",
            actor_id: keys::random(fake),
            likeable_type: "likeable",
            likeable_id: keys::random(fake),
            reaction: "like",
        })
    }

    /// Given by `actor` (the PHP `forActor`).
    ///
    /// # Panics
    ///
    /// When the reference's key doesn't fit the build's key type (`LIKES_KEY_TYPE`).
    #[must_use]
    pub fn for_actor(self, actor: &ModelRef) -> Self {
        let (kind, id) = parts(actor);
        self.state(move |like, _| like.actor_type(&kind).actor_id(id))
    }

    /// On `likeable` (the PHP `forLikeable`).
    ///
    /// # Panics
    ///
    /// When the reference's key doesn't fit the build's key type (`LIKES_KEY_TYPE`).
    #[must_use]
    pub fn for_likeable(self, likeable: &ModelRef) -> Self {
        let (kind, id) = parts(likeable);
        self.state(move |like, _| like.likeable_type(&kind).likeable_id(id))
    }

    /// Of the reaction type `reaction` (the PHP `ofType`).
    #[must_use]
    pub fn of_type(self, reaction: impl Into<String>) -> Self {
        let reaction = reaction.into();
        self.state(move |like, _| like.reaction(&reaction))
    }

    /// Already removed (`deleted_at` set).
    #[must_use]
    pub fn trashed(self) -> Self {
        self.state(|like, _| like.deleted_at(Some(laravel::now().timestamp())))
    }
}

// A factory is test tooling: a string key here is a mistake in the test, not host input.
#[allow(clippy::panic)]
fn parts(reference: &ModelRef) -> (String, HostKey) {
    match keys::parse(&reference.id) {
        Some(id) => (reference.kind.clone(), id),
        None => panic!(
            "the likes columns hold {} keys; [{}] has the key [{}]",
            keys::key_type(),
            reference.kind,
            reference.id
        ),
    }
}
