//! The contract's implementation: thin methods that check the input and run an action each.

use std::collections::HashMap;

use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actions::{AddLike, AddLikes, RemoveLike, RemoveLikes, SwitchReaction, ToggleLike};
use crate::contract::LikesApi;
use crate::data::{BulkLikeRequest, LikeData, LikeRequest, LikedState, ReactionSummary};
use crate::error::LikesError;
use crate::{actor, reads};

/// The package's API (the PHP `LikeManager`).
#[derive(Debug, Clone, Copy, Default)]
pub struct LikesManager;

impl LikesManager {
    /// The checked write: the actor resolved, the reaction type allowed.
    ///
    /// # Errors
    ///
    /// [`LikesError::NoAuthenticatedActor`], [`LikesError::InvalidReactionType`] or
    /// [`LikesError::UnsupportedKey`].
    pub async fn data(request: LikeRequest) -> Result<LikeData, LikesError> {
        let actor = actor::require(request.actor).await?;
        LikeData::new(actor, request.likeable, request.reaction.as_deref())
    }
}

#[async_trait]
impl LikesApi for LikesManager {
    async fn like(&self, request: LikeRequest) -> Result<bool, LikesError> {
        AddLike::new().execute(&Self::data(request).await?).await
    }

    async fn unlike(&self, request: LikeRequest) -> Result<bool, LikesError> {
        RemoveLike::new().execute(&Self::data(request).await?).await
    }

    async fn toggle(&self, request: LikeRequest) -> Result<bool, LikesError> {
        ToggleLike::new().execute(&Self::data(request).await?).await
    }

    async fn react(&self, request: LikeRequest) -> Result<bool, LikesError> {
        Box::pin(SwitchReaction::new().execute(&Self::data(request).await?)).await
    }

    async fn has(&self, request: LikeRequest) -> Result<bool, LikesError> {
        reads::has(&Self::data(request).await?).await
    }

    async fn like_many(&self, request: BulkLikeRequest) -> Result<(), LikesError> {
        let actor = actor::require(request.actor).await?;
        AddLikes::new()
            .execute(&actor, &request.likeables, request.reaction.as_deref())
            .await
    }

    async fn unlike_many(&self, request: BulkLikeRequest) -> Result<(), LikesError> {
        let actor = actor::require(request.actor).await?;
        RemoveLikes::new()
            .execute(&actor, &request.likeables, request.reaction.as_deref())
            .await
    }

    async fn count(&self, likeable: &ModelRef, reaction: Option<&str>) -> Result<u64, LikesError> {
        reads::count(likeable, reaction).await
    }

    async fn summary(&self, likeable: &ModelRef, viewer: Option<ModelRef>) -> Result<ReactionSummary, LikesError> {
        reads::summary(likeable, viewer).await
    }

    async fn liked_by(
        &self,
        likeable: &ModelRef,
        actor: &ModelRef,
        reaction: Option<&str>,
    ) -> Result<bool, LikesError> {
        reads::liked_by(likeable, actor, reaction).await
    }

    async fn counts(
        &self,
        likeables: &[ModelRef],
        reaction: Option<&str>,
    ) -> Result<HashMap<ModelRef, u64>, LikesError> {
        reads::counts(likeables, reaction).await
    }

    async fn liked_states(
        &self,
        likeables: &[ModelRef],
        viewer: Option<ModelRef>,
        reaction: Option<&str>,
    ) -> Result<HashMap<ModelRef, LikedState>, LikesError> {
        reads::liked_states(likeables, viewer, reaction).await
    }
}
