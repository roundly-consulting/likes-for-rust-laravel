//! Reaction types: the default, the allowlist and the preference order (the PHP `ReactionType`).

use laravel::db::{Builder, col};

use crate::config::LikesConfig;
use crate::error::{LikesError, Result};

/// The allowed reaction types, in preference order.
pub(crate) fn allowed() -> Vec<String> {
    LikesConfig::current().reactions.0
}

/// `reaction`, or the default when it is `None`, checked against the allowlist.
///
/// # Errors
///
/// [`LikesError::InvalidReactionType`] for a type outside `LIKES_REACTIONS`.
pub(crate) fn resolve(reaction: Option<&str>) -> Result<String> {
    let config = LikesConfig::current();
    let reaction = reaction.map_or_else(|| config.default_reaction().to_owned(), str::to_owned);
    if config.reactions.contains(&reaction) {
        Ok(reaction)
    } else {
        Err(LikesError::InvalidReactionType {
            reaction,
            allowed: config.reactions.0,
        })
    }
}

/// Orders a likes query by reaction preference: the order of `LIKES_REACTIONS`, then any type no
/// longer configured, alphabetically. This picks the viewer's reaction when they hold several,
/// by the same rule that breaks `top` ties.
pub(crate) fn order_by_preference<T>(query: Builder<T>) -> Builder<T> {
    query
        .in_order_of(col("likes.type"), allowed())
        .order_by(col("likes.type"))
}

/// Sorts reaction types by preference, as [`order_by_preference`] does in SQL.
pub(crate) fn preferred<'a>(types: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let allowed = allowed();
    types.into_iter().min_by(|left, right| {
        let rank = |reaction: &str| allowed.iter().position(|known| known == reaction).unwrap_or(usize::MAX);
        rank(left).cmp(&rank(right)).then_with(|| left.cmp(right))
    })
}
