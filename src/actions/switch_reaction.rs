use laravel::db;

use crate::data::LikeData;
use crate::error::{LikesError, Result};
use crate::events::{Liked, ReactionChanged, Unliked};
use crate::models::Like;
use crate::rows;

/// Reacts while keeping exactly one active reaction per actor + likeable (the PHP
/// `SwitchReactionAction`, `react()`). Where `like` lets typed reactions co-exist, `react`
/// collapses to one active row:
///
/// - no reaction yet → a fresh like ([`Liked`]);
/// - the requested type is already active → every other active reaction is removed
///   ([`Unliked`] each);
/// - another type is active → the newest switches to the requested type ([`ReactionChanged`]),
///   in place or by restoring the requested type's own removed row (the table holds one row per
///   type), and any further active reactions are removed ([`Unliked`] each);
/// - only removed reactions → the requested type's row (or the newest removed row, switched to
///   the requested type) is restored ([`Liked`]).
///
/// The rows are read and rewritten under a row lock in one transaction, and the events fire
/// after it commits, so two concurrent reacts can't both report the same change.
#[derive(Debug, Clone, Copy, Default)]
pub struct SwitchReaction;

enum Change {
    Liked(Liked),
    Unliked(Unliked),
    Changed(ReactionChanged),
}

impl SwitchReaction {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Reacts; `true` (a reaction now exists).
    ///
    /// # Errors
    ///
    /// For database failures.
    pub async fn execute(&self, data: &LikeData) -> Result<bool> {
        // Nothing to switch yet: the first reaction is a plain, race-safe insert, kept out of the
        // locked transaction (a locking read that finds no row takes a gap lock on MySQL, and two
        // such inserters deadlock each other).
        if !rows::exists(data).await?
            && let Some(like) = rows::activate(data).await?
        {
            liked(data, like).dispatch().await?;
        }

        let input = data.clone();
        let changes = Box::pin(db::transaction(async move |_| {
            collapse(&input).await.map_err(laravel::Error::from)
        }))
        .await
        .map_err(LikesError::lift)?;

        for change in changes {
            match change {
                Change::Liked(event) => event.dispatch().await?,
                Change::Unliked(event) => event.dispatch().await?,
                Change::Changed(event) => event.dispatch().await?,
            }
        }
        Ok(true)
    }
}

fn liked(data: &LikeData, like: Like) -> Liked {
    Liked {
        actor: data.actor.clone(),
        likeable: data.likeable.clone(),
        reaction: data.reaction.clone(),
        like,
    }
}

/// Brings the locked rows to exactly one active reaction of the requested type. A refused
/// switch (a concurrent request created the requested type after the lock) reads again once.
async fn collapse(data: &LikeData) -> Result<Vec<Change>> {
    for _attempt in 0..2 {
        let rows = rows::lock_all(data).await?;
        let target = rows.iter().find(|row| row.reaction == data.reaction).cloned();
        let mut others: Vec<Like> = rows
            .iter()
            .filter(|row| !row.trashed() && row.reaction != data.reaction)
            .cloned()
            .collect();
        others.sort_by_key(|row| std::cmp::Reverse(row.id));

        if let Some(target) = &target
            && !target.trashed()
        {
            return remove(data, others).await;
        }

        if others.is_empty() {
            // Only removed reactions: bring the requested one back, reusing a removed row.
            let newest = rows.iter().max_by(|left, right| left.id.cmp(&right.id)).cloned();
            let Some(mut reuse) = target.or(newest) else {
                // Every row vanished under us (a host deleted them): start afresh.
                return Ok(rows::activate(data)
                    .await?
                    .map_or_else(Vec::new, |like| vec![Change::Liked(liked(data, like))]));
            };
            if reuse.reaction != data.reaction {
                match rows::retype(&reuse, &data.reaction).await? {
                    Some(switched) => reuse = switched,
                    None => continue,
                }
            }
            rows::untrash(&mut reuse).await?;
            return Ok(vec![Change::Liked(liked(data, reuse))]);
        }

        let mut from = others.remove(0);
        let previous = from.reaction.clone();
        let like = if let Some(mut target) = target {
            // The requested type has its own removed row; the unique index forbids renaming
            // another row onto it, so restore it and retire the old reaction.
            rows::untrash(&mut target).await?;
            rows::trash(&mut from).await?;
            target
        } else {
            match rows::retype(&from, &data.reaction).await? {
                Some(switched) => switched,
                None => continue,
            }
        };

        let mut changes = vec![Change::Changed(ReactionChanged {
            actor: data.actor.clone(),
            likeable: data.likeable.clone(),
            from: previous,
            to: data.reaction.clone(),
            like,
        })];
        changes.extend(remove(data, others).await?);
        return Ok(changes);
    }
    Ok(Vec::new())
}

async fn remove(data: &LikeData, rows: Vec<Like>) -> Result<Vec<Change>> {
    let mut changes = Vec::new();
    for mut row in rows {
        rows::trash(&mut row).await?;
        changes.push(Change::Unliked(Unliked {
            actor: data.actor.clone(),
            likeable: data.likeable.clone(),
            reaction: row.reaction.clone(),
            like: row,
        }));
    }
    Ok(changes)
}
