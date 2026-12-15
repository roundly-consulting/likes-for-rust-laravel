//! A recording, still-performing test double (the PHP `Likes::fake()`).

use std::collections::HashMap;
use std::sync::Mutex;

use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actor;
use crate::contract::LikesApi;
use crate::data::{BulkLikeRequest, LikeData, LikeRequest, LikedState, ReactionSummary, canonical};
use crate::error::LikesError;
use crate::manager::LikesManager;
use crate::reactions;

/// What a recorded write did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// A like (also a toggle that liked, and each likeable of a bulk like).
    Like,
    /// An unlike (also a toggle that unliked, and each likeable of a bulk unlike).
    Unlike,
    /// A react.
    React,
}

/// One recorded write (the PHP `RecordedLike`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedLike {
    /// What it did.
    pub operation: Operation,
    /// Who acted (resolved).
    pub actor: ModelRef,
    /// On what.
    pub likeable: ModelRef,
    /// The reaction type (resolved).
    pub reaction: String,
}

impl RecordedLike {
    fn matches(&self, likeable: &ModelRef, reaction: Option<&str>) -> bool {
        self.likeable == same_key(likeable) && reaction.is_none_or(|reaction| self.reaction == reaction)
    }
}

/// The package's API for host tests: every write still runs against the database (so `has`,
/// counts and summaries read real state) and is recorded once it completes, for the `assert_*`
/// helpers. A write the package refuses (an unknown reaction type, no actor) throws before it is
/// recorded. A toggle records the like or unlike it performed; bulk writes record one entry per
/// likeable.
///
/// ```ignore
/// let fake = Arc::new(LikesFake::new());
/// app.swap_as(fake.clone() as Arc<dyn LikesApi>);
/// // … run the code under test …
/// fake.assert_liked_by(&ModelRef::of(&ada), &ModelRef::of(&post), None);
/// ```
#[derive(Debug, Default)]
pub struct LikesFake {
    manager: LikesManager,
    recorded: Mutex<Vec<RecordedLike>>,
}

impl LikesFake {
    /// An empty fake.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every recorded write, in order.
    pub fn recorded(&self) -> Vec<RecordedLike> {
        self.recorded
            .lock()
            .map_or_else(|_| Vec::new(), |recorded| recorded.clone())
    }

    fn record(&self, operation: Operation, data: &LikeData) {
        if let Ok(mut recorded) = self.recorded.lock() {
            recorded.push(RecordedLike {
                operation,
                actor: data.actor.clone(),
                likeable: data.likeable.clone(),
                reaction: data.reaction.clone(),
            });
        }
    }

    async fn record_bulk(&self, operation: Operation, request: &BulkLikeRequest) -> Result<(), LikesError> {
        let actor = actor::require(request.actor.clone()).await?;
        let reaction = reactions::resolve(request.reaction.as_deref())?;
        if let Ok(mut recorded) = self.recorded.lock() {
            for likeable in &request.likeables {
                recorded.push(RecordedLike {
                    operation,
                    actor: same_key(&actor),
                    likeable: same_key(likeable),
                    reaction: reaction.clone(),
                });
            }
        }
        Ok(())
    }

    fn operations(&self, operation: Operation) -> Vec<RecordedLike> {
        self.recorded()
            .into_iter()
            .filter(|record| record.operation == operation)
            .collect()
    }

    fn has_operation(
        &self,
        operation: Operation,
        likeable: &ModelRef,
        actor: Option<&ModelRef>,
        reaction: Option<&str>,
    ) -> bool {
        self.operations(operation).iter().any(|record| {
            record.matches(likeable, reaction) && actor.is_none_or(|actor| record.actor == same_key(actor))
        })
    }

    /// Asserts a like of `likeable` (of `reaction`, when given) was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_liked(&self, likeable: &ModelRef, reaction: Option<&str>) {
        assert!(
            self.has_operation(Operation::Like, likeable, None, reaction),
            "Expected a like to be recorded for the model, but none was."
        );
    }

    /// Asserts no like of `likeable` was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_not_liked(&self, likeable: &ModelRef) {
        assert!(
            !self.has_operation(Operation::Like, likeable, None, None),
            "Expected no like to be recorded for the model, but one was."
        );
    }

    /// Asserts `actor` liked `likeable` (with `reaction`, when given).
    ///
    /// # Panics
    ///
    /// When no such like was recorded.
    #[track_caller]
    pub fn assert_liked_by(&self, actor: &ModelRef, likeable: &ModelRef, reaction: Option<&str>) {
        assert!(
            self.has_operation(Operation::Like, likeable, Some(actor), reaction),
            "Expected the actor to have liked the model, but no such like was recorded."
        );
    }

    /// Asserts no like was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_liked(&self) {
        assert!(
            self.operations(Operation::Like).is_empty(),
            "Expected no likes to be recorded, but some were."
        );
    }

    /// Asserts exactly `count` likes were recorded.
    ///
    /// # Panics
    ///
    /// When another number was.
    #[track_caller]
    pub fn assert_liked_count(&self, count: usize) {
        assert_eq!(
            self.operations(Operation::Like).len(),
            count,
            "Expected [{count}] likes to be recorded."
        );
    }

    /// Asserts `likeable` was liked exactly `count` times.
    ///
    /// # Panics
    ///
    /// When it was liked another number of times.
    #[track_caller]
    pub fn assert_liked_times(&self, likeable: &ModelRef, count: usize) {
        let times = self
            .operations(Operation::Like)
            .iter()
            .filter(|record| record.matches(likeable, None))
            .count();
        assert_eq!(times, count, "Expected the model to be liked [{count}] times.");
    }

    /// Asserts an unlike of `likeable` was recorded (of `reaction`, by `by`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_unliked(&self, likeable: &ModelRef, reaction: Option<&str>, by: Option<&ModelRef>) {
        assert!(
            self.has_operation(Operation::Unlike, likeable, by, reaction),
            "Expected an unlike to be recorded for the model, but none was."
        );
    }

    /// Asserts no unlike was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_unliked(&self) {
        assert!(
            self.operations(Operation::Unlike).is_empty(),
            "Expected no unlikes to be recorded, but some were."
        );
    }

    /// Asserts a react on `likeable` was recorded (of `reaction`, by `by`, when given).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_reacted(&self, likeable: &ModelRef, reaction: Option<&str>, by: Option<&ModelRef>) {
        assert!(
            self.has_operation(Operation::React, likeable, by, reaction),
            "Expected a reaction to be recorded for the model, but none was."
        );
    }

    /// Asserts no react was recorded.
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_reacted(&self) {
        assert!(
            self.operations(Operation::React).is_empty(),
            "Expected no reactions to be recorded, but some were."
        );
    }
}

#[async_trait]
impl LikesApi for LikesFake {
    async fn like(&self, request: LikeRequest) -> Result<bool, LikesError> {
        let data = LikesManager::data(request.clone()).await?;
        let result = self.manager.like(request).await?;
        self.record(Operation::Like, &data);
        Ok(result)
    }

    async fn unlike(&self, request: LikeRequest) -> Result<bool, LikesError> {
        let data = LikesManager::data(request.clone()).await?;
        let result = self.manager.unlike(request).await?;
        self.record(Operation::Unlike, &data);
        Ok(result)
    }

    async fn toggle(&self, request: LikeRequest) -> Result<bool, LikesError> {
        let data = LikesManager::data(request.clone()).await?;
        let liked = self.manager.toggle(request).await?;
        self.record(if liked { Operation::Like } else { Operation::Unlike }, &data);
        Ok(liked)
    }

    async fn react(&self, request: LikeRequest) -> Result<bool, LikesError> {
        let data = LikesManager::data(request.clone()).await?;
        let result = self.manager.react(request).await?;
        self.record(Operation::React, &data);
        Ok(result)
    }

    async fn has(&self, request: LikeRequest) -> Result<bool, LikesError> {
        self.manager.has(request).await
    }

    async fn like_many(&self, request: BulkLikeRequest) -> Result<(), LikesError> {
        self.manager.like_many(request.clone()).await?;
        self.record_bulk(Operation::Like, &request).await
    }

    async fn unlike_many(&self, request: BulkLikeRequest) -> Result<(), LikesError> {
        self.manager.unlike_many(request.clone()).await?;
        self.record_bulk(Operation::Unlike, &request).await
    }

    async fn count(&self, likeable: &ModelRef, reaction: Option<&str>) -> Result<u64, LikesError> {
        self.manager.count(likeable, reaction).await
    }

    async fn summary(&self, likeable: &ModelRef, viewer: Option<ModelRef>) -> Result<ReactionSummary, LikesError> {
        self.manager.summary(likeable, viewer).await
    }

    async fn liked_by(
        &self,
        likeable: &ModelRef,
        actor: &ModelRef,
        reaction: Option<&str>,
    ) -> Result<bool, LikesError> {
        self.manager.liked_by(likeable, actor, reaction).await
    }

    async fn counts(
        &self,
        likeables: &[ModelRef],
        reaction: Option<&str>,
    ) -> Result<HashMap<ModelRef, u64>, LikesError> {
        self.manager.counts(likeables, reaction).await
    }

    async fn liked_states(
        &self,
        likeables: &[ModelRef],
        viewer: Option<ModelRef>,
        reaction: Option<&str>,
    ) -> Result<HashMap<ModelRef, LikedState>, LikesError> {
        self.manager.liked_states(likeables, viewer, reaction).await
    }
}

/// `reference` in the stored key form when the build can store its key, else as given (a
/// recorded write and an assertion then compare `"5"` and `5` as one key).
fn same_key(reference: &ModelRef) -> ModelRef {
    canonical(reference).unwrap_or_else(|_| reference.clone())
}
