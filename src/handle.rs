//! The facade stand-in and its builders: `likes()`, `likes_as(&user)`, `likes_for(&post)`.

use std::collections::HashMap;

use laravel::container::Inject;
use laravel::model::Model;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::contract::LikesApi;
use crate::data::{BulkLikeRequest, LikeRequest, LikedState, ReactionSummary};
use crate::error::{LikesError, Result};
use crate::resources::LikeResource;

/// The application's likes API (the PHP `Likes` facade): the manager, or the fake a test swapped
/// in.
///
/// # Errors
///
/// [`NoApplication`](package_toolkit_for_rust_laravel::app::NoApplication) (inside
/// [`LikesError::Framework`](crate::LikesError::Framework)) outside a running application, or when
/// the provider isn't registered.
pub async fn likes() -> Result<Inject<dyn LikesApi>> {
    Ok(package_toolkit_for_rust_laravel::app::resolve::<dyn LikesApi>().await?)
}

/// Writes as `actor` (the PHP `Likes::actor($user)`).
pub fn likes_as<A>(actor: &A) -> PendingLike
where
    A: Model<Key: Into<RefKey>>,
{
    PendingLike::new().actor(ModelRef::of(actor))
}

/// Reads of one likeable (the PHP `Likes::for($post)`).
pub fn likes_for<L>(likeable: &L) -> LikeableLikes
where
    L: Model<Key: Into<RefKey>>,
{
    LikeableLikes::new(ModelRef::of(likeable))
}

/// A write chain: an optional actor (the resolved one otherwise) and reaction type (the default
/// otherwise), then a verb (the PHP `PendingLike`). Every verb goes through [`likes()`], so a
/// fake sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PendingLike {
    actor: Option<ModelRef>,
    reaction: Option<String>,
}

impl PendingLike {
    /// A chain as the resolved actor with the default reaction.
    pub fn new() -> Self {
        Self::default()
    }

    /// As `actor`.
    #[must_use]
    pub fn actor(mut self, actor: ModelRef) -> Self {
        self.actor = Some(actor);
        self
    }

    /// With the reaction `reaction` (the PHP `as()`).
    #[must_use]
    pub fn reaction(mut self, reaction: impl Into<String>) -> Self {
        self.reaction = Some(reaction.into());
        self
    }

    pub(crate) fn request(&self, likeable: ModelRef) -> LikeRequest {
        LikeRequest {
            actor: self.actor.clone(),
            likeable,
            reaction: self.reaction.clone(),
        }
    }

    fn bulk<L>(&self, likeables: impl IntoIterator<Item = L>) -> BulkLikeRequest
    where
        L: Into<ModelRef>,
    {
        BulkLikeRequest {
            actor: self.actor.clone(),
            likeables: likeables.into_iter().map(Into::into).collect(),
            reaction: self.reaction.clone(),
        }
    }

    /// Ensures the like; `true`.
    ///
    /// # Errors
    ///
    /// See [`LikesApi::like`].
    pub async fn like<L: Model<Key: Into<RefKey>>>(&self, likeable: &L) -> Result<bool> {
        likes().await?.like(self.request(ModelRef::of(likeable))).await
    }

    /// Ensures no like; `false`.
    ///
    /// # Errors
    ///
    /// See [`LikesApi::like`].
    pub async fn unlike<L: Model<Key: Into<RefKey>>>(&self, likeable: &L) -> Result<bool> {
        likes().await?.unlike(self.request(ModelRef::of(likeable))).await
    }

    /// Toggles: `true` when a like now exists.
    ///
    /// # Errors
    ///
    /// See [`LikesApi::like`].
    pub async fn toggle<L: Model<Key: Into<RefKey>>>(&self, likeable: &L) -> Result<bool> {
        likes().await?.toggle(self.request(ModelRef::of(likeable))).await
    }

    /// Reacts, switching any existing reaction (one active reaction per likeable); `true`.
    ///
    /// # Errors
    ///
    /// See [`LikesApi::like`].
    pub async fn react<L: Model<Key: Into<RefKey>>>(&self, likeable: &L) -> Result<bool> {
        likes().await?.react(self.request(ModelRef::of(likeable))).await
    }

    /// Whether the actor actively likes `likeable` with the type.
    ///
    /// # Errors
    ///
    /// See [`LikesApi::like`].
    pub async fn has<L: Model<Key: Into<RefKey>>>(&self, likeable: &L) -> Result<bool> {
        likes().await?.has(self.request(ModelRef::of(likeable))).await
    }

    /// Likes every one of `likeables` (models' [`ModelRef`]s).
    ///
    /// # Errors
    ///
    /// See [`LikesApi::like_many`].
    pub async fn like_many(&self, likeables: impl IntoIterator<Item = ModelRef>) -> Result<()> {
        likes().await?.like_many(self.bulk(likeables)).await
    }

    /// Unlikes every one of `likeables`.
    ///
    /// # Errors
    ///
    /// See [`LikesApi::unlike_many`].
    pub async fn unlike_many(&self, likeables: impl IntoIterator<Item = ModelRef>) -> Result<()> {
        likes().await?.unlike_many(self.bulk(likeables)).await
    }
}

/// The read side of one likeable (the PHP `LikeableLikes`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LikeableLikes {
    likeable: ModelRef,
}

impl LikeableLikes {
    /// Reads of `likeable`.
    pub fn new(likeable: ModelRef) -> Self {
        Self { likeable }
    }

    /// The likeable.
    pub fn likeable(&self) -> &ModelRef {
        &self.likeable
    }

    /// Active likes, optionally of one type.
    ///
    /// # Errors
    ///
    /// See [`LikesApi::count`].
    pub async fn count(&self, reaction: Option<&str>) -> Result<u64> {
        likes().await?.count(&self.likeable, reaction).await
    }

    /// The reaction breakdown, with `viewer`'s reaction (the resolved actor when `None`).
    ///
    /// # Errors
    ///
    /// See [`LikesApi::summary`].
    pub async fn summary(&self, viewer: Option<ModelRef>) -> Result<ReactionSummary> {
        likes().await?.summary(&self.likeable, viewer).await
    }

    /// Whether `actor` actively likes it with `reaction` (or the default).
    ///
    /// # Errors
    ///
    /// See [`LikesApi::liked_by`].
    pub async fn liked_by(&self, actor: &ModelRef, reaction: Option<&str>) -> Result<bool> {
        likes().await?.liked_by(&self.likeable, actor, reaction).await
    }

    /// The API shape `{count, viewer_state, breakdown}` for `viewer` (the resolved actor when
    /// `None`).
    ///
    /// # Errors
    ///
    /// See [`LikesApi::summary`].
    pub async fn resource(&self, viewer: Option<ModelRef>) -> Result<LikeResource> {
        Ok(LikeResource::from(self.summary(viewer).await?))
    }
}

/// Active likes per likeable in one query (the PHP `withLikesCount()` on a page of models).
///
/// # Errors
///
/// See [`LikesApi::counts`].
pub async fn like_counts(likeables: &[ModelRef], reaction: Option<&str>) -> Result<HashMap<ModelRef, u64>> {
    likes().await?.counts(likeables, reaction).await
}

/// The viewer's state per likeable in one query (the PHP `withLikedState()` on a page).
///
/// # Errors
///
/// See [`LikesApi::liked_states`].
pub async fn liked_states(
    likeables: &[ModelRef],
    viewer: Option<ModelRef>,
    reaction: Option<&str>,
) -> Result<HashMap<ModelRef, LikedState>, LikesError> {
    likes().await?.liked_states(likeables, viewer, reaction).await
}
