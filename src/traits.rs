//! Host-model traits: one line (`impl GivesLikes for User {}`, `impl HasLikes for Post {}`) and
//! the model gets the PHP traits' methods. Every method goes through [`likes()`](crate::likes),
//! so a [`LikesFake`](crate::LikesFake) records calls made here too.

use laravel::db::Builder;
use laravel::model::Model;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::data::ReactionSummary;
use crate::error::Result;
use crate::handle::{LikeableLikes, PendingLike, likes};
use crate::models::Like;
use crate::resources::LikeResource;
use crate::scopes;

/// The actor side (the PHP `GivesLikes`).
pub trait GivesLikes: Model<Key: Into<RefKey>> {
    /// The write chain acting as this model, with `reaction` when given.
    fn likes_as_self(&self, reaction: Option<&str>) -> PendingLike {
        let pending = PendingLike::new().actor(ModelRef::of(self));
        match reaction {
            Some(reaction) => pending.reaction(reaction),
            None => pending,
        }
    }

    /// The likes this model gave (active rows; the PHP `likesGiven()`).
    ///
    /// # Errors
    ///
    /// [`LikesError::UnsupportedKey`](crate::LikesError::UnsupportedKey) for a model whose key
    /// isn't an integer: the `likes` columns hold integers.
    fn likes_given(&self) -> Result<Builder<Like>> {
        let me = ModelRef::of(self);
        let id = crate::data::key(&me)?;
        Ok(Like::query()
            .filter(Like::actor_type.eq(me.kind))
            .filter(Like::actor_id.eq(id))
            .filter(Like::active()))
    }

    /// Whether this model actively likes `model` with `reaction` (or the default).
    fn has_liked<L>(&self, model: &L, reaction: Option<&str>) -> impl Future<Output = Result<bool>> + Send
    where
        L: Model<Key: Into<RefKey>>,
    {
        let handle = LikeableLikes::new(ModelRef::of(model));
        let me = ModelRef::of(self);
        let reaction = reaction.map(str::to_owned);
        async move { handle.liked_by(&me, reaction.as_deref()).await }
    }

    /// Ensures this model likes `model`; `true`. Idempotent.
    fn like<L>(&self, model: &L, reaction: Option<&str>) -> impl Future<Output = Result<bool>> + Send
    where
        L: Model<Key: Into<RefKey>>,
    {
        let request = (self.likes_as_self(reaction), ModelRef::of(model));
        async move { write(request.0, Verb::Like, request.1).await }
    }

    /// Ensures this model doesn't like `model`; `false`. Idempotent.
    fn unlike<L>(&self, model: &L, reaction: Option<&str>) -> impl Future<Output = Result<bool>> + Send
    where
        L: Model<Key: Into<RefKey>>,
    {
        let request = (self.likes_as_self(reaction), ModelRef::of(model));
        async move { write(request.0, Verb::Unlike, request.1).await }
    }

    /// Toggles the like: `true` on like, `false` on unlike.
    fn toggle_like<L>(&self, model: &L, reaction: Option<&str>) -> impl Future<Output = Result<bool>> + Send
    where
        L: Model<Key: Into<RefKey>>,
    {
        let request = (self.likes_as_self(reaction), ModelRef::of(model));
        async move { write(request.0, Verb::Toggle, request.1).await }
    }

    /// Reacts to `model`, switching any existing reaction so this model keeps exactly one active
    /// reaction per likeable; `true`. Use [`like`](Self::like) for co-existing typed reactions.
    fn react<L>(&self, model: &L, reaction: Option<&str>) -> impl Future<Output = Result<bool>> + Send
    where
        L: Model<Key: Into<RefKey>>,
    {
        let request = (self.likes_as_self(reaction), ModelRef::of(model));
        async move { write(request.0, Verb::React, request.1).await }
    }

    /// The readable alias of [`react`](Self::react).
    fn switch_reaction<L>(&self, model: &L, reaction: Option<&str>) -> impl Future<Output = Result<bool>> + Send
    where
        L: Model<Key: Into<RefKey>>,
    {
        self.react(model, reaction)
    }

    /// Likes every one of `models`.
    fn like_many<L>(&self, models: &[L], reaction: Option<&str>) -> impl Future<Output = Result<()>> + Send
    where
        L: Model<Key: Into<RefKey>>,
    {
        let pending = self.likes_as_self(reaction);
        let refs: Vec<ModelRef> = models.iter().map(ModelRef::of).collect();
        async move { pending.like_many(refs).await }
    }

    /// Unlikes every one of `models`.
    fn unlike_many<L>(&self, models: &[L], reaction: Option<&str>) -> impl Future<Output = Result<()>> + Send
    where
        L: Model<Key: Into<RefKey>>,
    {
        let pending = self.likes_as_self(reaction);
        let refs: Vec<ModelRef> = models.iter().map(ModelRef::of).collect();
        async move { pending.unlike_many(refs).await }
    }

    /// The `L` models this model actively likes, each once (with `reaction`, only that type). A
    /// trashed `L` is left out ([`SoftDeletable`](crate::SoftDeletable)).
    ///
    /// # Errors
    ///
    /// For a reaction type outside the allowlist or a non-integer key.
    fn liked_items<L>(&self, reaction: Option<&str>) -> Result<Builder<L>>
    where
        L: crate::SoftDeletable,
    {
        scopes::liked_items::<L>(&ModelRef::of(self), reaction)
    }
}

enum Verb {
    Like,
    Unlike,
    Toggle,
    React,
}

async fn write(pending: PendingLike, verb: Verb, likeable: ModelRef) -> Result<bool> {
    let api = likes().await?;
    let request = pending.request(likeable);
    match verb {
        Verb::Like => api.like(request).await,
        Verb::Unlike => api.unlike(request).await,
        Verb::Toggle => api.toggle(request).await,
        Verb::React => api.react(request).await,
    }
}

/// The likeable side (the PHP `HasLikes`).
pub trait HasLikes: Model<Key: Into<RefKey>> {
    /// The likes on this model (active rows; the PHP `likesReceived()`).
    ///
    /// # Errors
    ///
    /// [`LikesError::UnsupportedKey`](crate::LikesError::UnsupportedKey) for a model whose key
    /// isn't an integer: the `likes` columns hold integers.
    fn likes_received(&self) -> Result<Builder<Like>> {
        let me = ModelRef::of(self);
        let id = crate::data::key(&me)?;
        Ok(Like::query()
            .filter(Like::likeable_type.eq(me.kind))
            .filter(Like::likeable_id.eq(id))
            .filter(Like::active()))
    }

    /// Whether `actor` actively likes this model with `reaction` (or the default).
    fn has_been_liked_by<A>(&self, actor: &A, reaction: Option<&str>) -> impl Future<Output = Result<bool>> + Send
    where
        A: Model<Key: Into<RefKey>>,
    {
        let handle = LikeableLikes::new(ModelRef::of(self));
        let actor = ModelRef::of(actor);
        let reaction = reaction.map(str::to_owned);
        async move { handle.liked_by(&actor, reaction.as_deref()).await }
    }

    /// The readable alias of [`has_been_liked_by`](Self::has_been_liked_by).
    fn is_liked_by<A>(&self, actor: &A, reaction: Option<&str>) -> impl Future<Output = Result<bool>> + Send
    where
        A: Model<Key: Into<RefKey>>,
    {
        self.has_been_liked_by(actor, reaction)
    }

    /// Active likes on this model, optionally of one type.
    fn likes_count(&self, reaction: Option<&str>) -> impl Future<Output = Result<u64>> + Send {
        let handle = LikeableLikes::new(ModelRef::of(self));
        let reaction = reaction.map(str::to_owned);
        async move { handle.count(reaction.as_deref()).await }
    }

    /// The per-type breakdown, with `viewer`'s reaction (the resolved actor when `None`).
    fn reaction_summary(&self, viewer: Option<ModelRef>) -> impl Future<Output = Result<ReactionSummary>> + Send {
        let handle = LikeableLikes::new(ModelRef::of(self));
        async move { handle.summary(viewer).await }
    }

    /// The API shape `{count, viewer_state, breakdown}` (the PHP `toLikeArray()`).
    fn to_like_array(&self, viewer: Option<ModelRef>) -> impl Future<Output = Result<LikeResource>> + Send {
        let handle = LikeableLikes::new(ModelRef::of(self));
        async move { handle.resource(viewer).await }
    }
}
