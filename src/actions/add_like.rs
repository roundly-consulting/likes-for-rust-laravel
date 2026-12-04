use crate::data::LikeData;
use crate::error::Result;
use crate::events::Liked;
use crate::rows;

/// Ensures the actor likes the likeable (the PHP `LikeAction`).
///
/// Idempotent, also under concurrency: a no-op when already liked, a removed row is restored
/// rather than duplicated, and a concurrent duplicate is refused by the unique index, so exactly
/// one [`Liked`] fires per real change.
#[derive(Debug, Clone, Copy, Default)]
pub struct AddLike;

impl AddLike {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Likes; `true` (a like now exists), for symmetry with [`ToggleLike`](super::ToggleLike).
    ///
    /// # Errors
    ///
    /// For database failures.
    pub async fn execute(&self, data: &LikeData) -> Result<bool> {
        if let Some(like) = rows::activate(data).await? {
            Liked {
                actor: data.actor.clone(),
                likeable: data.likeable.clone(),
                reaction: data.reaction.clone(),
                like,
            }
            .dispatch()
            .await?;
        }
        Ok(true)
    }
}
