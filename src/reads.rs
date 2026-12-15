//! The read side (the PHP `LikeableLikes`): every query is scoped to exactly one likeable's morph
//! name and key, so a same-id row of another type never counts.

use std::collections::{BTreeMap, HashMap};

use laravel::db::{self, Builder, Condition, col};
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::actor;
use crate::config::LikesConfig;
use crate::data::{LikeData, LikedState, ReactionSummary, canonical, key};
use crate::error::Result;
use crate::keys::{self, HostKey};
use crate::reactions;

fn on(likeable: &ModelRef) -> Result<Condition> {
    Ok(col("likes.likeable_type").eq(likeable.kind.clone())
        & col("likes.likeable_id").eq(key(likeable)?)
        & col("likes.deleted_at").is_null())
}

fn by(actor: &ModelRef) -> Result<Condition> {
    Ok(col("likes.actor_type").eq(actor.kind.clone()) & col("likes.actor_id").eq(key(actor)?))
}

fn likes() -> Builder {
    db::table("likes")
}

/// Active likes on `likeable`, optionally of one (allowed) type.
pub(crate) async fn count(likeable: &ModelRef, reaction: Option<&str>) -> Result<u64> {
    let mut query = likes().filter(on(likeable)?);
    if let Some(reaction) = reaction {
        query = query.filter(col("likes.type").eq(reactions::resolve(Some(reaction))?));
    }
    Ok(query.count().await?)
}

/// Whether `actor` actively likes `likeable` with `reaction` (or the default).
pub(crate) async fn liked_by(likeable: &ModelRef, actor: &ModelRef, reaction: Option<&str>) -> Result<bool> {
    let data = LikeData::new(actor.clone(), likeable.clone(), reaction)?;
    has(&data).await
}

/// Whether the write's actor actively likes with its type.
pub(crate) async fn has(data: &LikeData) -> Result<bool> {
    Ok(likes()
        .filter(on(&data.likeable)?)
        .filter(by(&data.actor)?)
        .filter(col("likes.type").eq(data.reaction.clone()))
        .exists()
        .await?)
}

/// The per-type breakdown in two queries: a grouped count and the viewer's reaction. The viewer
/// defaults to the resolved actor; a guest has none.
pub(crate) async fn summary(likeable: &ModelRef, viewer: Option<ModelRef>) -> Result<ReactionSummary> {
    let rows: Vec<(String, i64)> = likes()
        .select(("type", col("*").count().alias("aggregate")))
        .filter(on(likeable)?)
        .group_by(["type"])
        // GROUP BY guarantees no order: MySQL returns the groups in index order.
        .order_by("type")
        .get()
        .await?;
    let counts: BTreeMap<String, u64> = rows
        .into_iter()
        .map(|(reaction, count)| (reaction, u64::try_from(count).unwrap_or_default()))
        .collect();
    let total = counts.values().sum();
    let top = top(&counts);
    let viewer_reaction = match actor::resolve(viewer).await? {
        Some(viewer) => {
            reactions::order_by_preference(likes().filter(on(likeable)?).filter(by(&viewer)?))
                .value::<String>("likes.type")
                .await?
        }
        None => None,
    };
    Ok(ReactionSummary {
        counts,
        total,
        top,
        viewer_reaction,
    })
}

/// The most-used type, a tie going to the earliest configured type; when no configured type is
/// present, the most-used present type, a tie going to the alphabetically first.
fn top(counts: &BTreeMap<String, u64>) -> Option<String> {
    if counts.is_empty() {
        return None;
    }
    let config = LikesConfig::current();
    let mut best: Option<(&str, u64)> = None;
    for reaction in &config.reactions.0 {
        let count = counts.get(reaction).copied().unwrap_or(0);
        if best.is_none_or(|(_, most)| count > most) {
            best = Some((reaction, count));
        }
    }
    match best {
        Some((reaction, count)) if count > 0 => Some(reaction.to_owned()),
        _ => counts
            .iter()
            .fold(None::<(&String, u64)>, |best, (reaction, &count)| match best {
                Some((_, most)) if most >= count => best,
                _ => Some((reaction, count)),
            })
            .map(|(reaction, _)| reaction.clone()),
    }
}

/// Each canonical reference → the caller's own spellings of it, so a result is keyed by the
/// reference the caller passed (`"5"`, an upper-case UUID), not only the stored form.
fn callers(likeables: &[ModelRef]) -> Result<HashMap<ModelRef, Vec<&ModelRef>>> {
    let mut callers: HashMap<ModelRef, Vec<&ModelRef>> = HashMap::new();
    for likeable in likeables {
        callers.entry(canonical(likeable)?).or_default().push(likeable);
    }
    Ok(callers)
}

fn any_of(likeables: &[ModelRef]) -> Result<Condition> {
    let mut by_type: BTreeMap<&str, Vec<HostKey>> = BTreeMap::new();
    for likeable in likeables {
        by_type.entry(likeable.kind.as_str()).or_default().push(key(likeable)?);
    }
    Ok(db::any(by_type.into_iter().map(|(kind, ids)| {
        col("likes.likeable_type").eq(kind.to_owned()) & col("likes.likeable_id").is_in(ids)
    })))
}

/// Active likes per likeable in one query (the PHP `withLikesCount()` for a page of models).
pub(crate) async fn counts(likeables: &[ModelRef], reaction: Option<&str>) -> Result<HashMap<ModelRef, u64>> {
    let mut counts: HashMap<ModelRef, u64> = likeables.iter().map(|likeable| (likeable.clone(), 0)).collect();
    if likeables.is_empty() {
        return Ok(counts);
    }
    let mut query = likes()
        .select(("likeable_type", "likeable_id", col("*").count().alias("aggregate")))
        .filter(any_of(likeables)?)
        .filter(col("likes.deleted_at").is_null())
        .group_by(["likeable_type", "likeable_id"]);
    if let Some(reaction) = reaction {
        query = query.filter(col("likes.type").eq(reactions::resolve(Some(reaction))?));
    }
    let callers = callers(likeables)?;
    let rows: Vec<(String, HostKey, i64)> = query.get().await?;
    for (kind, id, count) in rows {
        for caller in callers
            .get(&ModelRef::new(kind, keys::to_ref(&id)))
            .into_iter()
            .flatten()
        {
            counts.insert((*caller).clone(), u64::try_from(count).unwrap_or_default());
        }
    }
    Ok(counts)
}

/// The viewer's state per likeable in one query (the PHP `withLikedState()` for a page of
/// models). A guest gets `is_liked: false` everywhere.
pub(crate) async fn liked_states(
    likeables: &[ModelRef],
    viewer: Option<ModelRef>,
    reaction: Option<&str>,
) -> Result<HashMap<ModelRef, LikedState>> {
    let mut states: HashMap<ModelRef, LikedState> = likeables
        .iter()
        .map(|likeable| (likeable.clone(), LikedState::default()))
        .collect();
    let reaction = reaction
        .map(|reaction| reactions::resolve(Some(reaction)))
        .transpose()?;
    let Some(viewer) = actor::resolve(viewer).await? else {
        return Ok(states);
    };
    if likeables.is_empty() {
        return Ok(states);
    }
    let mut query = likes()
        .select(["likeable_type", "likeable_id", "type"])
        .filter(any_of(likeables)?)
        .filter(by(&viewer)?)
        .filter(col("likes.deleted_at").is_null());
    if let Some(reaction) = reaction {
        query = query.filter(col("likes.type").eq(reaction));
    }
    let callers = callers(likeables)?;
    let rows: Vec<(String, HostKey, String)> = query.get().await?;
    let mut held: HashMap<ModelRef, Vec<String>> = HashMap::new();
    for (kind, id, reaction) in rows {
        for caller in callers
            .get(&ModelRef::new(kind, keys::to_ref(&id)))
            .into_iter()
            .flatten()
        {
            held.entry((*caller).clone()).or_default().push(reaction.clone());
        }
    }
    for (likeable, reactions_held) in held {
        let preferred = reactions::preferred(reactions_held.iter().map(String::as_str)).map(str::to_owned);
        states.insert(
            likeable,
            LikedState {
                is_liked: true,
                liked_reaction: preferred,
            },
        );
    }
    Ok(states)
}
