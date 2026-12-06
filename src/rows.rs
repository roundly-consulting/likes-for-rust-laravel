//! Race-safe row writes shared by the like actions (the PHP `LikeRows`).
//!
//! The table holds one row per actor + likeable + reaction type, under a unique index that covers
//! soft-deleted rows, and a like is switched on and off through `deleted_at`. Two requests can
//! still land between a read and a write (a double-click, a second tab, a retry), so every write
//! is guarded by the database rather than by the read:
//!
//! - a new row goes in inside a savepoint: the unique index refuses the losing insert and that
//!   request adopts the winner's row instead;
//! - restoring or removing a row re-reads it under `lock_for_update` in a transaction and writes
//!   only if it is still in the state the caller saw.
//!
//! Every write returns the row only when *this* call changed it, so the calling action fires its
//! event exactly once per real change.

use laravel::db::{self, Condition};
use laravel::model::{create, update};

use crate::data::LikeData;
use crate::error::{LikesError, Result};
use crate::keys::HostKey;
use crate::models::Like;

fn pair(actor_type: &str, actor_id: HostKey, likeable_type: &str, likeable_id: HostKey) -> Condition {
    Like::actor_type.eq(actor_type.to_owned())
        & Like::actor_id.eq(actor_id)
        & Like::likeable_type.eq(likeable_type.to_owned())
        & Like::likeable_id.eq(likeable_id)
}

fn of(data: &LikeData) -> Condition {
    pair(
        &data.actor.kind,
        data.actor_key(),
        &data.likeable.kind,
        data.likeable_key(),
    )
}

fn exact(data: &LikeData) -> Condition {
    of(data) & Like::reaction.eq(data.reaction.clone())
}

/// Makes the actor's like of this type active. The row when this call created or restored it,
/// `None` when it was already active.
pub(crate) async fn activate(data: &LikeData) -> Result<Option<Like>> {
    let existing = Like::query().filter(exact(data)).first().await?;
    #[allow(clippy::single_match_else)] // the insert branch is the long one; an early return reads worse
    let row = match existing {
        Some(row) => row,
        None => {
            let values = data.clone();
            let inserted = db::transaction(async move |_| {
                create!(Like {
                    actor_type: values.actor.kind.clone(),
                    actor_id: values.actor_key(),
                    likeable_type: values.likeable.kind.clone(),
                    likeable_id: values.likeable_key(),
                    reaction: values.reaction.clone(),
                })
                .await
            })
            .await;
            match inserted {
                Ok(like) => return Ok(Some(like)),
                // A concurrent request inserted it first: adopt the winner's row.
                Err(error) if db::is_unique_violation(&error) => {
                    match Like::query().filter(exact(data)).first().await? {
                        Some(row) => row,
                        None => return Err(LikesError::lift(error)),
                    }
                }
                Err(error) => return Err(LikesError::lift(error)),
            }
        }
    };
    if row.trashed() { restore(row).await } else { Ok(None) }
}

/// The actor's active like of this type, if any.
pub(crate) async fn active(data: &LikeData) -> Result<Option<Like>> {
    Ok(Like::query().filter(exact(data) & Like::active()).first().await?)
}

/// Whether the actor actively likes with this type.
pub(crate) async fn is_active(data: &LikeData) -> Result<bool> {
    Ok(Like::query().filter(exact(data) & Like::active()).exists().await?)
}

/// Soft-deletes an active row. The row when this call removed it, `None` when another request
/// removed it first.
pub(crate) async fn remove(row: &Like) -> Result<Option<Like>> {
    let id = row.id;
    let removed = db::transaction(async move |_| {
        let Some(mut locked) = Like::query().filter(Like::id.eq(id)).lock_for_update().first().await? else {
            return Ok(None);
        };
        if locked.trashed() {
            return Ok(None);
        }
        update!(locked {
            deleted_at: Some(laravel::now().timestamp())
        })
        .await?;
        Ok(Some(locked))
    })
    .await?;
    Ok(removed)
}

/// Restores a soft-deleted row. The row when this call restored it, `None` when another request
/// restored it first.
pub(crate) async fn restore(row: Like) -> Result<Option<Like>> {
    let id = row.id;
    let restored = db::transaction(async move |_| {
        let Some(mut locked) = Like::query().filter(Like::id.eq(id)).lock_for_update().first().await? else {
            return Ok(None);
        };
        if !locked.trashed() {
            return Ok(None);
        }
        update!(locked { deleted_at: None }).await?;
        Ok(Some(locked))
    })
    .await?;
    Ok(restored)
}

/// Whether the actor holds any row, active or removed, on the likeable.
pub(crate) async fn exists(data: &LikeData) -> Result<bool> {
    Ok(Like::query().filter(of(data)).exists().await?)
}

/// Every row the actor holds on the likeable (one per type, removed ones included), oldest
/// first, locked for update. Call it inside a transaction.
pub(crate) async fn lock_all(data: &LikeData) -> Result<Vec<Like>> {
    Ok(Like::query()
        .filter(of(data))
        .order_by(Like::id.asc())
        .lock_for_update()
        .get()
        .await?)
}

/// Switches a row's reaction type in place. `None`, leaving the row untouched, when a row of the
/// target type appeared since it was read and the unique index refused the switch. Runs in a
/// savepoint so a refusal doesn't abort the surrounding transaction.
pub(crate) async fn retype(row: &Like, reaction: &str) -> Result<Option<Like>> {
    let mut changed = row.clone();
    let reaction = reaction.to_owned();
    let switched = db::transaction(async move |_| {
        update!(changed { reaction: reaction }).await?;
        Ok(changed)
    })
    .await;
    match switched {
        Ok(row) => Ok(Some(row)),
        Err(error) if db::is_unique_violation(&error) => Ok(None),
        Err(error) => Err(LikesError::lift(error)),
    }
}

/// Removes a row inside the caller's transaction (already locked).
pub(crate) async fn trash(row: &mut Like) -> Result<()> {
    update!(row {
        deleted_at: Some(laravel::now().timestamp())
    })
    .await?;
    Ok(())
}

/// Restores a row inside the caller's transaction (already locked).
pub(crate) async fn untrash(row: &mut Like) -> Result<()> {
    update!(row { deleted_at: None }).await?;
    Ok(())
}
