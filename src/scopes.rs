//! Query pieces for host models (the PHP `HasLikes` scopes and `GivesLikes::likedItems`).
//!
//! Each function is generic over the host model and correlates a likes subquery with its table,
//! so it drops into the host's own queries:
//!
//! ```ignore
//! use likes_for_rust_laravel::scopes;
//!
//! // Posts Ada liked, most liked first.
//! let posts = Post::query()
//!     .filter(scopes::liked_by::<Post>(&ModelRef::of(&ada), None)?)
//!     .order_by(scopes::likes_count::<Post>(None)?.desc())
//!     .get()
//!     .await?;
//!
//! // A score column on a table query.
//! let rows = db::table("posts").add_select([scopes::like_score::<Post>(None)?.alias("like_score")]);
//! ```
//!
//! A model query can't carry extra columns, so `withLikesCount` / `withLikedState` on a page of
//! models are the batch reads [`LikesApi::counts`](crate::LikesApi::counts) and
//! [`LikesApi::liked_states`](crate::LikesApi::liked_states).

use laravel::db::{self, Builder, Condition, Expr, col};
use laravel::model::Model;
use package_toolkit_for_rust_laravel::database::{SoftDeletable, query_without_trashed};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::config::LikesConfig;
use crate::data::key;
use crate::error::Result;
use crate::{reactions, trending};

fn owner<M: Model>() -> Expr {
    col(format!("{}.{}", M::META.table, M::META.key.name()))
}

/// The active likes on the outer row of `M`, optionally of one (allowed) type.
fn received<M: Model>(reaction: Option<&str>) -> Result<Builder> {
    let mut query = db::table("likes")
        .filter(col("likes.likeable_type").eq(M::META.morph))
        .filter(col("likes.likeable_id").eq(owner::<M>()))
        .filter(col("likes.deleted_at").is_null());
    if let Some(reaction) = reaction {
        query = query.filter(col("likes.type").eq(reactions::resolve(Some(reaction))?));
    }
    Ok(query)
}

fn by_actor(query: Builder, actor: &ModelRef) -> Result<Builder> {
    Ok(query
        .filter(col("likes.actor_id").eq(key(actor)?))
        .filter(col("likes.actor_type").eq(actor.kind.clone())))
}

/// Rows `actor` actively liked (with `reaction`, or any type) — the PHP `whereLikedBy`.
///
/// # Errors
///
/// For a reaction type outside the allowlist or a non-integer key.
pub fn liked_by<M: Model>(actor: &ModelRef, reaction: Option<&str>) -> Result<Condition> {
    Ok(db::exists(by_actor(received::<M>(reaction)?, actor)?))
}

/// Rows `actor` hasn't liked (with `reaction`, or any type) — the PHP `whereNotLikedBy`.
///
/// # Errors
///
/// As [`liked_by`].
pub fn not_liked_by<M: Model>(actor: &ModelRef, reaction: Option<&str>) -> Result<Condition> {
    Ok(!liked_by::<M>(actor, reaction)?)
}

/// The row's active like count (with `reaction`, or every type): `order_by(.. .desc())` is the
/// PHP `orderByLikesDesc`, `.alias("likes_count")` its `withLikesCount`.
///
/// # Errors
///
/// For a reaction type outside the allowlist.
pub fn likes_count<M: Model>(reaction: Option<&str>) -> Result<Expr> {
    Ok(db::expr(received::<M>(reaction)?.select([col("*").count()])))
}

/// The row's weighted reaction score (`LIKES_WEIGHTS`, `LIKES_DEFAULT_WEIGHT`; with no weights,
/// the like count) — the PHP `orderByLikeScore`'s `like_score`.
///
/// # Errors
///
/// For a reaction type outside the allowlist.
pub fn like_score<M: Model>(reaction: Option<&str>) -> Result<Expr> {
    let score = trending::weighted_sum(&LikesConfig::current());
    Ok(db::expr(received::<M>(reaction)?.select([Expr::from(score)])))
}

/// The row's trending score: recent reactions boosted by `LIKES_TRENDING_RECENT_MULTIPLIER`
/// plus the all-time weighted score, or the host's raw SQL for the default connection's driver
/// (`LIKES_TRENDING_DRIVER_EXPRESSIONS`) — the PHP `orderByTrending`'s `trending_score`.
///
/// # Errors
///
/// For a reaction type outside the allowlist, or no database connection.
pub fn trending_score<M: Model>(reaction: Option<&str>) -> Result<Expr> {
    let score = trending::trending(
        &LikesConfig::current(),
        trending::driver_name()?,
        laravel::now().timestamp(),
    );
    Ok(db::expr(received::<M>(reaction)?.select([Expr::from(score)])))
}

/// `1` when `actor` actively reacted to the row (with `reaction`, or any type), else `0`; a guest
/// (`None`) gets `0` — the PHP `withLikedState`'s `is_liked`.
///
/// # Errors
///
/// For a reaction type outside the allowlist or a non-integer key.
pub fn is_liked<M: Model>(actor: Option<&ModelRef>, reaction: Option<&str>) -> Result<Expr> {
    let Some(actor) = actor else {
        return Ok(Expr::from(db::raw!("0")));
    };
    let query = by_actor(received::<M>(reaction)?, actor)?;
    Ok(db::expr(query.select([Expr::from(db::raw!(
        "case when count(*) > 0 then 1 else 0 end"
    ))])))
}

/// The reaction `actor` left on the row (the first configured one when several; with
/// `reaction`, only that type), or `NULL`; a guest gets `NULL` — the PHP `withLikedState`'s
/// `liked_reaction`.
///
/// # Errors
///
/// For a reaction type outside the allowlist or a non-integer key.
pub fn liked_reaction<M: Model>(actor: Option<&ModelRef>, reaction: Option<&str>) -> Result<Expr> {
    let Some(actor) = actor else {
        return Ok(Expr::from(db::raw!("null")));
    };
    let query = reactions::order_by_preference(by_actor(received::<M>(reaction)?, actor)?)
        .select(["likes.type"])
        .limit(1);
    Ok(db::expr(query))
}

/// The `M` models `actor` actively likes, each once however many reactions it holds (with
/// `reaction`, only that type) — the PHP `likesOf` / `likedItems`. Chain, paginate or `get()` it.
/// A trashed `M` is left out ([`SoftDeletable`]), as PHP's `SoftDeletes` scope does.
///
/// # Errors
///
/// For a reaction type outside the allowlist or a non-integer key.
pub fn liked_items<M: SoftDeletable>(actor: &ModelRef, reaction: Option<&str>) -> Result<Builder<M>> {
    let mut liked = db::table("likes")
        .select(["likes.likeable_id"])
        .filter(col("likes.likeable_type").eq(M::META.morph))
        .filter(col("likes.deleted_at").is_null());
    if let Some(reaction) = reaction {
        liked = liked.filter(col("likes.type").eq(reactions::resolve(Some(reaction))?));
    }
    let liked = by_actor(liked, actor)?;
    Ok(query_without_trashed::<M>().filter(owner::<M>().is_in(liked)))
}
