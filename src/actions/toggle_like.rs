use super::{AddLike, RemoveLike};
use crate::data::LikeData;
use crate::error::Result;
use crate::rows;

/// Toggles the actor's like of one type (the PHP `ToggleLikeAction`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ToggleLike {
    like: AddLike,
    unlike: RemoveLike,
}

impl ToggleLike {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// `true` when a like now exists, `false` when it was removed.
    ///
    /// # Errors
    ///
    /// For database failures.
    pub async fn execute(&self, data: &LikeData) -> Result<bool> {
        if rows::is_active(data).await? {
            self.unlike.execute(data).await
        } else {
            self.like.execute(data).await
        }
    }
}
