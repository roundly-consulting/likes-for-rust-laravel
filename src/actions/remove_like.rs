use crate::data::LikeData;
use crate::error::Result;
use crate::events::Unliked;
use crate::rows;

/// Ensures the actor doesn't like the likeable (the PHP `UnlikeAction`).
///
/// Idempotent, also under concurrency: a no-op when the like is absent, and of two racing
/// unlikes only the one that removed the row fires [`Unliked`].
#[derive(Debug, Clone, Copy, Default)]
pub struct RemoveLike;

impl RemoveLike {
    /// The action.
    pub fn new() -> Self {
        Self
    }

    /// Unlikes; `false` (no like exists), for symmetry with [`ToggleLike`](super::ToggleLike).
    ///
    /// # Errors
    ///
    /// For database failures.
    pub async fn execute(&self, data: &LikeData) -> Result<bool> {
        let removed = match rows::active(data).await? {
            Some(like) => rows::remove(&like).await?,
            None => None,
        };
        if let Some(like) = removed {
            Unliked {
                actor: data.actor.clone(),
                likeable: data.likeable.clone(),
                reaction: data.reaction.clone(),
                like,
            }
            .dispatch()
            .await?;
        }
        Ok(false)
    }
}
