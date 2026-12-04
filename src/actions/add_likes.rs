use package_toolkit_for_rust_laravel::reference::ModelRef;

use super::AddLike;
use crate::data::LikeData;
use crate::error::Result;

/// Likes many likeables as one actor (the PHP `LikeManyAction`): idempotent per likeable, a
/// [`Liked`](crate::events::Liked) per new or restored like.
#[derive(Debug, Clone, Copy, Default)]
pub struct AddLikes {
    like: AddLike,
}

impl AddLikes {
    /// The action.
    pub fn new() -> Self {
        Self::default()
    }

    /// Likes each of `likeables` as `actor` with `reaction` (or the default).
    ///
    /// # Errors
    ///
    /// For a refused reaction type or key, and database failures; likeables before the failing
    /// one stay liked.
    pub async fn execute(&self, actor: &ModelRef, likeables: &[ModelRef], reaction: Option<&str>) -> Result<()> {
        for likeable in likeables {
            let data = LikeData::new(actor.clone(), likeable.clone(), reaction)?;
            self.like.execute(&data).await?;
        }
        Ok(())
    }
}
