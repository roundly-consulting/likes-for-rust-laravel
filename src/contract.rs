//! The package's API as a contract, so a test can swap in [`LikesFake`](crate::LikesFake).

use std::collections::HashMap;

use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::{BulkLikeRequest, LikeRequest, LikedState, ReactionSummary};
use crate::error::LikesError;

/// Everything the package offers an application (the PHP `Likes` facade). Most code uses the
/// builders instead: `likes_as(&user).like(&post)`, `likes_for(&post).summary(None)`, or the
/// [`GivesLikes`](crate::GivesLikes) / [`HasLikes`](crate::HasLikes) traits.
///
/// Writes without an actor ask the [`ResolveActor`](crate::ResolveActor) in the container.
#[async_trait]
pub trait LikesApi: Send + Sync {
    /// Ensures the actor likes the likeable; `true`. Idempotent.
    ///
    /// # Errors
    ///
    /// [`LikesError::NoAuthenticatedActor`], [`LikesError::InvalidReactionType`],
    /// [`LikesError::UnsupportedKey`], or a database failure.
    async fn like(&self, request: LikeRequest) -> Result<bool, LikesError>;

    /// Ensures the actor doesn't like the likeable; `false`. Idempotent.
    ///
    /// # Errors
    ///
    /// As [`like`](Self::like).
    async fn unlike(&self, request: LikeRequest) -> Result<bool, LikesError>;

    /// Toggles the like: `true` when one now exists, `false` when it was removed.
    ///
    /// # Errors
    ///
    /// As [`like`](Self::like).
    async fn toggle(&self, request: LikeRequest) -> Result<bool, LikesError>;

    /// Reacts, keeping exactly one active reaction per actor + likeable; `true`.
    ///
    /// # Errors
    ///
    /// As [`like`](Self::like).
    async fn react(&self, request: LikeRequest) -> Result<bool, LikesError>;

    /// Whether the actor actively likes the likeable with the type (or the default).
    ///
    /// # Errors
    ///
    /// As [`like`](Self::like).
    async fn has(&self, request: LikeRequest) -> Result<bool, LikesError>;

    /// Likes every likeable as the actor.
    ///
    /// # Errors
    ///
    /// As [`like`](Self::like); likeables before the failing one stay liked.
    async fn like_many(&self, request: BulkLikeRequest) -> Result<(), LikesError>;

    /// Unlikes every likeable as the actor.
    ///
    /// # Errors
    ///
    /// As [`like`](Self::like).
    async fn unlike_many(&self, request: BulkLikeRequest) -> Result<(), LikesError>;

    /// Active likes on `likeable`, optionally of one type.
    ///
    /// # Errors
    ///
    /// For a reaction type outside the allowlist, a non-integer key or a database failure.
    async fn count(&self, likeable: &ModelRef, reaction: Option<&str>) -> Result<u64, LikesError>;

    /// The reaction breakdown of `likeable`, with `viewer`'s reaction (the resolved actor when
    /// `None`; a guest has none).
    ///
    /// # Errors
    ///
    /// For a non-integer key or a database failure.
    async fn summary(&self, likeable: &ModelRef, viewer: Option<ModelRef>) -> Result<ReactionSummary, LikesError>;

    /// Whether `actor` actively likes `likeable` with the type (or the default).
    ///
    /// # Errors
    ///
    /// For a reaction type outside the allowlist, a non-integer key or a database failure.
    async fn liked_by(&self, likeable: &ModelRef, actor: &ModelRef, reaction: Option<&str>)
    -> Result<bool, LikesError>;

    /// Active likes per likeable, in one query; a likeable without likes maps to `0`.
    ///
    /// # Errors
    ///
    /// As [`count`](Self::count).
    async fn counts(
        &self,
        likeables: &[ModelRef],
        reaction: Option<&str>,
    ) -> Result<HashMap<ModelRef, u64>, LikesError>;

    /// The viewer's state per likeable, in one query (the resolved actor when `None`; a guest is
    /// never liked).
    ///
    /// # Errors
    ///
    /// As [`count`](Self::count).
    async fn liked_states(
        &self,
        likeables: &[ModelRef],
        viewer: Option<ModelRef>,
        reaction: Option<&str>,
    ) -> Result<HashMap<ModelRef, LikedState>, LikesError>;
}
